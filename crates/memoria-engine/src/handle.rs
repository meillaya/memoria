//! Shared snapshot + IPC request handling. Status, history, doctor and
//! clipboard reads are served without touching the engine thread; only
//! start/stop/cancel/reload/shutdown are forwarded to it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossbeam_channel::Sender;
use memoria_core::config::Config;
use memoria_core::ipc::{Request, Response};
use memoria_core::state::Phase;
use memoria_platform::Paths;
use memoria_store::{History, HistoryEntry};

use crate::service::Command;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TranscriptionResult {
    pub ok: bool,
    pub text: String,
    pub raw_text: String,
    pub engine: String,
    pub model: String,
    pub language: String,
    pub duration_ms: u32,
    pub asr_ms: u64,
    /// Time spent waiting for the optional local LLM cleanup (0 when off/failed).
    pub llm_ms: u64,
    pub inject_ms: u64,
    /// Stop → inserted, including ASR and injection; excludes capture time.
    pub total_ms: u64,
    pub mode: String,
    pub app_id: Option<String>,
    pub warning: Option<String>,
    pub guard_triggered: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    pub phase: Phase,
    pub started_ms: Option<u64>,
    pub updated_ms: u64,
    pub model: String,
    pub last_error: Option<String>,
    pub last: Option<TranscriptionResult>,
    pub version: String,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            started_ms: None,
            updated_ms: 0,
            model: String::new(),
            last_error: None,
            last: None,
            version: VERSION.into(),
        }
    }
}

impl Snapshot {
    pub fn new(cfg: &Config) -> Self {
        Self {
            phase: Phase::Idle,
            started_ms: None,
            updated_ms: now_ms(),
            model: cfg.asr.model.clone(),
            last_error: None,
            last: None,
            version: VERSION.into(),
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_default()
    }
}

#[derive(Clone)]
pub struct EngineHandle {
    tx: Sender<Command>,
    pub paths: Paths,
    snapshot: Arc<Mutex<Snapshot>>,
    history: Arc<Mutex<History>>,
    level: Arc<AtomicU32>,
}

impl EngineHandle {
    pub fn new(
        tx: Sender<Command>,
        paths: Paths,
        snapshot: Arc<Mutex<Snapshot>>,
        history: Arc<Mutex<History>>,
        level: Arc<AtomicU32>,
    ) -> Self {
        Self {
            tx,
            paths,
            snapshot,
            history,
            level,
        }
    }

    /// Current input level in dBFS (updated during recording).
    pub fn level_dbfs(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn history(&self) -> Arc<Mutex<History>> {
        self.history.clone()
    }

    /// Ask the engine thread to load the configured model in the background.
    pub fn warm(&self) {
        let _ = self.tx.send(Command::Warm);
    }

    /// Handle one IPC request. Never panics on malformed state.
    pub fn request(&self, req: Request) -> Response {
        match req {
            Request::Ping => Response::ok(serde_json::json!({"pong": true, "version": VERSION})),
            Request::Status => {
                let snap = self.snapshot();
                Response::ok(snap.to_json())
            }
            Request::Toggle => self.send_wait(
                |reply| Command::Toggle {
                    overrides: Default::default(),
                    reply,
                },
                Duration::from_secs(300),
            ),
            Request::Start { overrides } => self.send_wait(
                |reply| Command::Start { overrides, reply },
                Duration::from_secs(15),
            ),
            Request::Stop => {
                self.send_wait(|reply| Command::Stop { reply }, Duration::from_secs(300))
            }
            Request::Cancel => {
                self.send_wait(|reply| Command::Cancel { reply }, Duration::from_secs(15))
            }
            Request::Reload => {
                self.send_wait(|reply| Command::Reload { reply }, Duration::from_secs(15))
            }
            Request::Shutdown => {
                self.send_wait(|reply| Command::Shutdown { reply }, Duration::from_secs(5))
            }
            Request::History {
                query,
                limit,
                offset,
            } => {
                let h = match self.history.lock() {
                    Ok(h) => h,
                    Err(_) => return Response::error("history is unavailable", 1),
                };
                match h.list(query.as_deref(), limit.unwrap_or(50), offset.unwrap_or(0)) {
                    Ok(entries) => Response::ok(serde_json::json!({"entries": entries})),
                    Err(e) => Response::error(e.to_string(), 1),
                }
            }
            Request::CopyLast => {
                let text = self
                    .snapshot()
                    .last
                    .map(|l| l.text)
                    .filter(|t| !t.is_empty())
                    .or_else(|| {
                        self.history
                            .lock()
                            .ok()
                            .and_then(|h| h.last().ok().flatten())
                            .map(|e: HistoryEntry| e.text)
                    });
                match text {
                    Some(t) if !t.is_empty() => match memoria_insert::copy_to_clipboard(&t) {
                        Ok(()) => Response::ok(
                            serde_json::json!({"copied": true, "chars": t.chars().count()}),
                        ),
                        Err(e) => Response::error(e, 1),
                    },
                    _ => Response::error("no transcript to copy", 1),
                }
            }
            Request::Settings { page } => Response::ok(
                serde_json::json!({"page": page, "note": "settings are shown by the Memoria app"}),
            ),
            Request::Doctor => Response::ok(self.doctor()),
        }
    }

    fn send_wait<F>(&self, make: F, timeout: Duration) -> Response
    where
        F: FnOnce(Sender<Response>) -> Command,
    {
        let (reply_tx, reply_rx) = crossbeam_channel::bounded(1);
        if self.tx.send(make(reply_tx)).is_err() {
            return Response::error("engine is not running", 1);
        }
        match reply_rx.recv_timeout(timeout) {
            Ok(resp) => resp,
            Err(_) => Response::error("engine did not answer in time", 1),
        }
    }

    fn doctor(&self) -> serde_json::Value {
        let snap = self.snapshot();
        let focus = memoria_insert::focused_window();
        let model_dirs: Vec<PathBuf> = {
            let mut d = Vec::new();
            if let Some(extra) = std::env::var_os("MEMORIA_MODEL_DIR") {
                d.extend(std::env::split_paths(&extra));
            }
            d.push(self.paths.models_dir());
            d
        };
        let manifest = memoria_core::models::ModelManifest::embedded();
        let installed: Vec<String> = manifest
            .models
            .iter()
            .filter(|m| memoria_core::models::find_model_file(&model_dirs, m).is_some())
            .map(|m| m.id.clone())
            .collect();
        let config = memoria_core::config::Config::load(
            self.paths.system_config().as_deref(),
            &self.paths.config_file(),
        );
        let cfg_ok = match &config {
            Ok(l) => {
                serde_json::json!({"ok": true, "path": self.paths.config_file(), "system_keys": l.system_keys, "user_keys": l.user_keys, "env_keys": l.env_keys})
            }
            Err(e) => serde_json::json!({"ok": false, "error": e.to_string()}),
        };
        serde_json::json!({
            "version": VERSION,
            "platform": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "phase": snap.phase,
            "model": snap.model,
            "last_error": snap.last_error,
            "paths": {
                "config": self.paths.config_file(),
                "system_config": self.paths.system_config(),
                "data": self.paths.data_dir,
                "runtime": self.paths.runtime_dir,
                "socket": self.paths.socket_path(),
                "models": self.paths.models_dir(),
            },
            "models": {"manifest": manifest.models.len(), "installed": installed, "dirs": model_dirs},
            "focus": {"available": focus.available, "app_id": focus.window.app_id, "window_id": focus.window.window_id, "error": focus.error},
            "config": cfg_ok,
        })
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
