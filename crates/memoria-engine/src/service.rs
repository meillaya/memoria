//! Engine thread and state machine.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crossbeam_channel::{Receiver, Sender, bounded};
use memoria_audio::Capture;
use memoria_core::config::{Config, NewlineMode};
use memoria_core::error::Result;
use memoria_core::ipc::{Response, StartOverrides};
use memoria_core::rules::{CleanupSettings, cleanup};
use memoria_core::state::{Phase, WindowRef};
use memoria_core::vad;
use memoria_platform::Paths;
use memoria_store::{History, NewEntry};

use crate::handle::{EngineHandle, Snapshot, TranscriptionResult};

pub const DEFAULT_PROMPT_MAX_WORDS: usize = 64;

/// A loaded ASR engine. Implementations are driven from the engine thread only.
pub trait Transcriber: Send {
    /// Engine name (e.g. "whisper").
    fn engine(&self) -> String;
    /// Model id/name.
    fn model(&self) -> String;
    /// Transcribe 16 kHz mono f32 samples.
    fn transcribe(
        &mut self,
        samples: &[f32],
        language: &str,
        prompt: Option<&str>,
    ) -> Result<Transcription>;
}

#[derive(Debug, Clone)]
pub struct Transcription {
    pub text: String,
    pub asr_ms: u64,
}

/// Creates loaded transcribers. The app wires `transcribe-rs` here; tests use a
/// fake. `model_dirs` are searched for the configured model.
pub type TranscriberFactory =
    Arc<dyn Fn(&Config, &[PathBuf]) -> Result<Box<dyn Transcriber>> + Send + Sync>;

pub enum Command {
    Warm,
    Toggle {
        overrides: StartOverrides,
        reply: Sender<Response>,
    },
    Start {
        overrides: StartOverrides,
        reply: Sender<Response>,
    },
    Stop {
        reply: Sender<Response>,
    },
    Cancel {
        reply: Sender<Response>,
    },
    Reload {
        reply: Sender<Response>,
    },
    AutoStop {
        generation: u64,
    },
    Shutdown {
        reply: Sender<Response>,
    },
}

struct Session {
    cfg: Config,
    started_ms: u64,
    start_focus: Option<WindowRef>,
}

struct EngineState {
    paths: Paths,
    loaded: memoria_core::config::LoadedConfig,
    transcriber: Option<Box<dyn Transcriber>>,
    capture: Capture,
    factory: TranscriberFactory,
    history: Arc<Mutex<History>>,
    snapshot: Arc<Mutex<Snapshot>>,
    generation: Arc<AtomicU64>,
    level: Arc<AtomicU32>,
}

impl EngineState {
    fn model_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(extra) = std::env::var_os("MEMORIA_MODEL_DIR") {
            dirs.extend(std::env::split_paths(&extra));
        }
        dirs.extend(self.loaded.config.models.dirs.iter().cloned());
        dirs.push(self.paths.models_dir());
        dirs
    }

    fn publish(&self, phase: Phase, started_ms: Option<u64>, last_error: Option<String>) {
        let mut snap = self.snapshot.lock().unwrap_or_else(|p| p.into_inner());
        snap.phase = phase;
        snap.started_ms = started_ms;
        snap.last_error = last_error;
        snap.model = self.loaded.config.asr.model.clone();
        snap.updated_ms = now_ms();
    }

    fn update_last(&self, result: TranscriptionResult) {
        let mut snap = self.snapshot.lock().unwrap_or_else(|p| p.into_inner());
        snap.phase = Phase::Idle;
        snap.started_ms = None;
        snap.last_error = None;
        snap.last = Some(result);
        snap.updated_ms = now_ms();
    }
}

pub struct Engine {
    state: EngineState,
    session: Option<Session>,
    commands: Receiver<Command>,
    tx: Sender<Command>,
    handle: EngineHandle,
}

impl Engine {
    /// Build the engine, its command channel and the shared handle. The
    /// transcriber is loaded lazily (or immediately if `warm` is true).
    pub fn new(paths: Paths, factory: TranscriberFactory, warm: bool) -> Result<Self> {
        paths.ensure_runtime()?;
        paths.ensure_data()?;
        let system = paths.system_config();
        let loaded = Config::load(system.as_deref(), &paths.config_file())?;
        let history = History::open(&paths.db_file())?;
        // Apply history retention at startup (daily use starts the app daily).
        let retention_days = loaded.config.history.retention_days.max(1) as i64;
        let cutoff = (now_ms() as i64) - retention_days * 24 * 60 * 60 * 1000;
        if let Err(e) = history.prune_before(cutoff) {
            tracing::warn!("history retention prune failed: {e}");
        }
        let history = Arc::new(Mutex::new(history));
        let snapshot = Arc::new(Mutex::new(Snapshot::default()));
        let (tx, commands) = bounded::<Command>(32);
        let capture = Capture::new();
        let level = capture.level_handle();
        let state = EngineState {
            paths: paths.clone(),
            loaded,
            transcriber: None,
            capture,
            factory,
            history,
            snapshot,
            generation: Arc::new(AtomicU64::new(1)),
            level: level.clone(),
        };
        {
            let mut s = state.snapshot.lock().unwrap();
            *s = Snapshot::new(&state.loaded.config);
        }
        let handle = EngineHandle::new(
            tx.clone(),
            paths,
            state.snapshot.clone(),
            state.history.clone(),
            level,
        );
        let mut engine = Self {
            state,
            session: None,
            commands,
            tx,
            handle,
        };
        if warm && let Err(e) = engine.ensure_transcriber() {
            tracing::warn!("model warm-up failed: {e}");
        }
        Ok(engine)
    }

    pub fn handle(&self) -> EngineHandle {
        self.handle.clone()
    }

    /// Run the engine loop on the current thread until shutdown. Returns when a
    /// `Shutdown` command has been answered.
    pub fn run(mut self) {
        while let Ok(cmd) = self.commands.recv() {
            let shutdown = self.process(cmd);
            if shutdown {
                break;
            }
        }
    }

    /// Entry for tests: process commands until shutdown manually.
    pub fn run_until_shutdown(&mut self) {
        while let Ok(cmd) = self.commands.recv() {
            if self.process(cmd) {
                break;
            }
        }
    }

    fn process(&mut self, cmd: Command) -> bool {
        match cmd {
            Command::Warm => {
                if let Err(e) = self.ensure_transcriber() {
                    tracing::warn!("model warm-up failed: {e}");
                }
            }
            Command::Toggle { overrides, reply } => {
                let phase = self.snapshot_phase();
                let resp = if phase == Phase::Recording {
                    self.do_stop()
                } else if phase == Phase::Idle || phase == Phase::Error {
                    self.do_start(overrides)
                } else {
                    Response::error(format!("busy: {phase:?}"), 1)
                };
                let _ = reply.send(resp);
            }
            Command::Start { overrides, reply } => {
                let phase = self.snapshot_phase();
                let resp = if phase == Phase::Idle || phase == Phase::Error {
                    self.do_start(overrides)
                } else {
                    Response::error(format!("cannot start: {phase:?}"), 1)
                };
                let _ = reply.send(resp);
            }
            Command::Stop { reply } => {
                let phase = self.snapshot_phase();
                let resp = if phase == Phase::Recording {
                    self.do_stop()
                } else {
                    Response::error("not recording", 1)
                };
                let _ = reply.send(resp);
            }
            Command::Cancel { reply } => {
                let phase = self.snapshot_phase();
                if phase == Phase::Recording {
                    let _ = self.state.capture.stop();
                    self.state.publish(Phase::Idle, None, None);
                }
                let _ = reply.send(Response::ok(serde_json::json!({"cancelled": true})));
            }
            Command::Reload { reply } => {
                let system = self.state.paths.system_config();
                let result = Config::load(system.as_deref(), &self.state.paths.config_file());
                let resp = match result {
                    Ok(loaded) => {
                        let asr_changed = self.state.loaded.config.asr != loaded.config.asr;
                        let days = loaded.config.history.retention_days.max(1) as i64;
                        if let Ok(h) = self.state.history.lock() {
                            let cutoff = (now_ms() as i64) - days * 24 * 60 * 60 * 1000;
                            let _ = h.prune_before(cutoff);
                        }
                        self.state.loaded = loaded;
                        // Keep the warm model unless the ASR settings changed.
                        if asr_changed {
                            self.state.transcriber = None;
                        }
                        self.state.publish(Phase::Idle, None, None);
                        Response::ok(
                            serde_json::json!({"reloaded": true, "asr_changed": asr_changed}),
                        )
                    }
                    Err(e) => Response::error(e.to_string(), 1),
                };
                let _ = reply.send(resp);
            }
            Command::AutoStop { generation } => {
                if self.state.generation.load(Ordering::SeqCst) == generation
                    && self.snapshot_phase() == Phase::Recording
                {
                    let _ = self.do_stop();
                }
            }
            Command::Shutdown { reply } => {
                let _ = self.state.capture.stop();
                let _ = reply.send(Response::ok_empty());
                return true;
            }
        }
        false
    }

    fn snapshot_phase(&self) -> Phase {
        self.state
            .snapshot
            .lock()
            .map(|s| s.phase)
            .unwrap_or(Phase::Idle)
    }

    fn ensure_transcriber(&mut self) -> Result<()> {
        if self.state.transcriber.is_some() {
            return Ok(());
        }
        let dirs = self.state.model_dirs();
        let t = (self.state.factory)(&self.state.loaded.config, &dirs)?;
        self.state.transcriber = Some(t);
        Ok(())
    }

    fn do_start(&mut self, overrides: StartOverrides) -> Response {
        // Apply per-session overrides to a clone of the config.
        let mut cfg = self.state.loaded.config.clone();
        if let Some(m) = overrides.model {
            cfg.asr.model = m;
        }
        if let Some(l) = overrides.language {
            cfg.general.language = l;
        }
        if let Some(method) = overrides.method {
            cfg.insertion.method = method;
        }
        if let Err(e) = cfg.validate() {
            return Response::error(format!("invalid overrides: {e}"), 1);
        }
        let focus = memoria_insert::focused_window();
        let start_focus = if focus.available {
            Some(focus.window.clone())
        } else {
            None
        };
        let source = if cfg.audio.input == "default" || cfg.audio.input.trim().is_empty() {
            None
        } else {
            Some(cfg.audio.input.as_str())
        };
        if let Err(e) = self.state.capture.start(source) {
            self.state.publish(Phase::Idle, None, Some(e.to_string()));
            return Response::error(e.to_string(), 1);
        }
        let generation = self.state.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let started_ms = now_ms();
        let silence_stop_ms = cfg.audio.silence_stop_ms;
        let vad_threshold = cfg.vad.threshold_dbfs;
        let session = Session {
            cfg,
            started_ms,
            start_focus,
        };
        self.state.publish(Phase::Recording, Some(started_ms), None);
        // Max-utterance watchdog.
        let max = session.cfg.audio.max_utterance_seconds.max(1) as u64;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(max));
            let _ = tx.send(Command::AutoStop { generation });
        });
        if silence_stop_ms > 0 {
            // Optional end-of-speech stop: only after speech has been heard, so
            // starting a recording in a quiet room never stops before the user speaks.
            let level = self.state.level.clone();
            let generation_now = self.state.generation.clone();
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let mut saw_speech = false;
                let mut quiet_since: Option<Instant> = None;
                loop {
                    if generation_now.load(Ordering::SeqCst) != generation {
                        break;
                    }
                    let db = f32::from_bits(level.load(Ordering::Relaxed));
                    if db > vad_threshold {
                        saw_speech = true;
                        quiet_since = None;
                    } else if saw_speech {
                        let since = *quiet_since.get_or_insert_with(Instant::now);
                        if since.elapsed() >= Duration::from_millis(silence_stop_ms as u64) {
                            let _ = tx.send(Command::AutoStop { generation });
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
            });
        }
        // Remember the session in the snapshot-adjacent state (single active session).
        self.session = Some(session);
        Response::ok(serde_json::json!({"state": "recording"}))
    }

    fn do_stop(&mut self) -> Response {
        let Some(session) = self.session.take() else {
            return Response::error("not recording", 1);
        };
        let t_total = Instant::now();
        let capture_result = self.state.capture.stop();
        self.state
            .publish(Phase::Transcribing, Some(session.started_ms), None);
        let capture = match capture_result {
            Ok(c) => c,
            Err(e) => {
                self.state.publish(Phase::Idle, None, Some(e.to_string()));
                return Response::error(e.to_string(), 1);
            }
        };
        let duration_ms = (capture.samples.len() as u64 * 1000 / capture.sample_rate as u64) as u32;
        let (trimmed, vad_info) =
            vad::trim(&capture.samples, capture.sample_rate, &session.cfg.vad);
        if !vad_info.speech_detected {
            let result = TranscriptionResult {
                ok: true,
                text: String::new(),
                raw_text: String::new(),
                engine: String::new(),
                model: session.cfg.asr.model.clone(),
                language: session.cfg.general.language.clone(),
                duration_ms,
                asr_ms: 0,
                llm_ms: 0,
                inject_ms: 0,
                total_ms: t_total.elapsed().as_millis() as u64,
                mode: "none".into(),
                app_id: session.start_focus.as_ref().and_then(|w| w.app_id.clone()),
                warning: Some(format!(
                    "no speech detected ({})",
                    vad_info.reason.unwrap_or_default()
                )),
                guard_triggered: false,
            };
            self.state.update_last(result.clone());
            return Response::ok(serde_json::to_value(result).unwrap_or_default());
        }
        if let Err(e) = self.ensure_transcriber() {
            self.state.publish(Phase::Idle, None, Some(e.to_string()));
            return Response::error(e.to_string(), 3);
        }
        let prompt = build_prompt(&session.cfg.cleanup.dictionary);
        let transcription = match self
            .state
            .transcriber
            .as_mut()
            .expect("ensured")
            .transcribe(&trimmed, &session.cfg.general.language, prompt.as_deref())
        {
            Ok(t) => t,
            Err(e) => {
                self.state.publish(Phase::Idle, None, Some(e.to_string()));
                return Response::error(e.to_string(), 1);
            }
        };
        self.state
            .publish(Phase::Cleaning, Some(session.started_ms), None);
        let raw_text = transcription.text.trim().to_string();
        let settings = CleanupSettings::from((
            &session.cfg.cleanup,
            session.cfg.general.trailing_space,
            session.cfg.insertion.newlines,
        ));
        let cleaned = cleanup(&raw_text, &settings);
        let mut text = if cleaned.discarded {
            String::new()
        } else {
            cleaned.text.clone()
        };
        let mut llm_ms = 0u64;
        let mut llm_warning: Option<String> = None;
        if session.cfg.llm.enabled && !text.is_empty() {
            let t_llm = Instant::now();
            match crate::llm::rewrite(&text, &session.cfg.llm) {
                Ok(rewritten) => {
                    let mut out = rewritten;
                    if matches!(session.cfg.insertion.newlines, NewlineMode::Space) {
                        out = out.split_whitespace().collect::<Vec<_>>().join(" ");
                    }
                    if session.cfg.general.trailing_space && !out.ends_with(char::is_whitespace) {
                        out.push(' ');
                    }
                    text = out;
                }
                Err(e) => {
                    // Never lose the transcript: fall back to rule-cleaned text.
                    llm_warning = Some(format!(
                        "local LLM cleanup failed; inserted rule-cleaned text: {e}"
                    ));
                }
            }
            llm_ms = t_llm.elapsed().as_millis() as u64;
        }
        self.state
            .publish(Phase::Inserting, Some(session.started_ms), None);
        let outcome = if text.is_empty() {
            memoria_insert::InjectOutcome {
                ok: true,
                mode: "none".into(),
                method: "none".into(),
                chars: 0,
                inject_ms: 0,
                detail: "nothing to insert".into(),
                guard_triggered: false,
                start_window: session.start_focus.clone(),
                current_window: None,
            }
        } else if session.cfg.general.dry_run {
            memoria_insert::InjectOutcome {
                ok: true,
                mode: "dry-run".into(),
                method: "none".into(),
                chars: text.chars().count(),
                inject_ms: 0,
                detail: "dry-run: injection skipped".into(),
                guard_triggered: false,
                start_window: session.start_focus.clone(),
                current_window: None,
            }
        } else {
            memoria_insert::inject_text(&text, &session.cfg.insertion, session.start_focus.as_ref())
        };
        let engine = self
            .state
            .transcriber
            .as_ref()
            .map(|t| t.engine())
            .unwrap_or_default();
        let model = self
            .state
            .transcriber
            .as_ref()
            .map(|t| t.model())
            .unwrap_or_else(|| session.cfg.asr.model.clone());
        let result = TranscriptionResult {
            ok: outcome.ok,
            text: text.clone(),
            raw_text: raw_text.clone(),
            engine: engine.clone(),
            model: model.clone(),
            language: session.cfg.general.language.clone(),
            duration_ms,
            asr_ms: transcription.asr_ms,
            llm_ms,
            inject_ms: outcome.inject_ms,
            total_ms: t_total.elapsed().as_millis() as u64,
            mode: outcome.mode.clone(),
            app_id: session.start_focus.as_ref().and_then(|w| w.app_id.clone()),
            warning: match (outcome.guard_triggered, llm_warning) {
                (true, Some(w)) => Some(format!("focus changed; text copied to clipboard; {w}")),
                (true, None) => Some("focus changed; text copied to clipboard".into()),
                (false, w) => w,
            },
            guard_triggered: outcome.guard_triggered,
        };
        if self.state.loaded.config.history.enabled && !text.is_empty() {
            let entry = NewEntry {
                ts: now_ms() as i64,
                text: text.clone(),
                app_id: session.start_focus.as_ref().and_then(|w| w.app_id.clone()),
                app_name: None,
                duration_ms: Some(duration_ms),
                latency_ms: Some(result.total_ms as u32),
                engine: Some(engine),
                model: Some(model),
                inserted: matches!(outcome.mode.as_str(), "typed" | "pasted"),
                mode: Some(outcome.mode.clone()),
            };
            if let Ok(h) = self.state.history.lock() {
                let _ = h.insert(&entry);
            }
        }
        self.state.update_last(result.clone());
        Response::ok(serde_json::to_value(result).unwrap_or_default())
    }
}

fn build_prompt(dictionary: &[memoria_core::config::Replacement]) -> Option<String> {
    let mut words: Vec<String> = Vec::new();
    for r in dictionary {
        if !r.to.trim().is_empty() {
            words.push(r.to.clone());
        }
    }
    words.truncate(DEFAULT_PROMPT_MAX_WORDS);
    if words.is_empty() {
        None
    } else {
        Some(words.join(", "))
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
