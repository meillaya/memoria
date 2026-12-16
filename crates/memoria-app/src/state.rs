//! Application state and config/history/model actions (no rendering here).

use std::collections::BTreeSet;
use std::path::PathBuf;

use memoria_audio::SourceInfo;
use memoria_core::config::{
    Config, InsertionMethod, LoadedConfig, NewlineMode, NonAsciiMode, UnknownFocus,
};
use memoria_core::ipc::{Request, Response};
use memoria_core::models::{ModelManifest, ModelSpec};
use memoria_engine::{EngineHandle, Snapshot};
use memoria_platform::Paths;
use memoria_store::HistoryEntry;
use rune::{AppHandle, TextEdit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Onboarding,
    General,
    Audio,
    Models,
    Insertion,
    Dictionary,
    Snippets,
    Commands,
    History,
    About,
}

impl Page {
    pub const ALL: [Page; 9] = [
        Page::General,
        Page::Audio,
        Page::Models,
        Page::Insertion,
        Page::Dictionary,
        Page::Snippets,
        Page::Commands,
        Page::History,
        Page::About,
    ];

    pub fn from_key(key: &str) -> Option<Page> {
        match key {
            "general" => Some(Page::General),
            "audio" => Some(Page::Audio),
            "models" => Some(Page::Models),
            "insertion" => Some(Page::Insertion),
            "dictionary" => Some(Page::Dictionary),
            "snippets" => Some(Page::Snippets),
            "commands" => Some(Page::Commands),
            "history" => Some(Page::History),
            "about" => Some(Page::About),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Page::Onboarding => "onboarding",
            Page::General => "general",
            Page::Audio => "audio",
            Page::Models => "models",
            Page::Insertion => "insertion",
            Page::Dictionary => "dictionary",
            Page::Snippets => "snippets",
            Page::Commands => "commands",
            Page::History => "history",
            Page::About => "about",
        }
    }

    pub fn title(self) -> &'static str {
        use crate::copy as c;
        match self {
            Page::Onboarding => c::ONBOARD_TITLE,
            Page::General => c::PAGE_GENERAL,
            Page::Audio => c::PAGE_AUDIO,
            Page::Models => c::PAGE_MODELS,
            Page::Insertion => c::PAGE_INSERTION,
            Page::Dictionary => c::PAGE_DICTIONARY,
            Page::Snippets => c::PAGE_SNIPPETS,
            Page::Commands => c::PAGE_COMMANDS,
            Page::History => c::PAGE_HISTORY,
            Page::About => c::PAGE_ABOUT,
        }
    }
}

#[derive(Clone)]
pub struct ModelRow {
    pub spec: ModelSpec,
    pub installed: bool,
    pub active: bool,
}

pub struct AppState {
    pub engine: Option<EngineHandle>,
    pub paths: Option<Paths>,
    pub headless: bool,
    pub snap: Snapshot,
    pub page: Page,
    pub cfg: Config,
    pub system_keys: BTreeSet<String>,
    pub user_keys: BTreeSet<String>,
    pub config_error: Option<String>,
    pub history: Vec<HistoryEntry>,
    pub query: String,
    pub search: TextEdit,
    pub sources: Vec<SourceInfo>,
    pub models: Vec<ModelRow>,
    pub status: Option<String>,
    pub downloading: Option<(String, String)>,
    pub dict_from: TextEdit,
    pub dict_to: TextEdit,
    pub snip_say: TextEdit,
    pub snip_insert: TextEdit,
    pub per_app_id: TextEdit,
    pub app_handle: Option<AppHandle<AppState>>,
    pub clear_armed: bool,
}

impl AppState {
    pub fn new(engine: Option<EngineHandle>, paths: Option<Paths>, headless: bool) -> Self {
        let cfg = match &paths {
            Some(p) if !headless => Config::load(p.system_config().as_deref(), &p.config_file()),
            _ => Ok(LoadedConfig::default()),
        };
        let (cfg, system_keys, user_keys, config_error) = match cfg {
            Ok(l) => (l.config, l.system_keys, l.user_keys, None),
            Err(e) => (
                Config::default(),
                BTreeSet::new(),
                BTreeSet::new(),
                Some(e.to_string()),
            ),
        };
        let first_run = !cfg.general.onboarded && !headless && paths.is_some();
        let mut s = Self {
            engine,
            paths,
            headless,
            snap: Snapshot::default(),
            page: if first_run {
                Page::Onboarding
            } else {
                Page::General
            },
            cfg,
            system_keys,
            user_keys,
            config_error,
            history: Vec::new(),
            query: String::new(),
            search: TextEdit::new(""),
            sources: Vec::new(),
            models: Vec::new(),
            status: None,
            downloading: None,
            dict_from: TextEdit::new(""),
            dict_to: TextEdit::new(""),
            snip_say: TextEdit::new(""),
            snip_insert: TextEdit::new(""),
            per_app_id: TextEdit::new(""),
            app_handle: None,
            clear_armed: false,
        };
        if let Some(eng) = &s.engine {
            s.snap = eng.snapshot();
        }
        s.refresh_models();
        if !s.headless {
            s.refresh_history();
            s.refresh_sources();
        }
        s
    }

    pub fn refresh_history(&mut self) {
        let Some(eng) = &self.engine else { return };
        let q = if self.query.trim().is_empty() {
            None
        } else {
            Some(self.query.trim())
        };
        match eng.history().lock() {
            Ok(h) => match h.list(q, 200, 0) {
                Ok(rows) => self.history = rows,
                Err(e) => self.status = Some(e.to_string()),
            },
            Err(_) => self.status = Some("history is unavailable".into()),
        }
    }

    pub fn refresh_sources(&mut self) {
        if self.headless {
            return;
        }
        self.sources = memoria_audio::list_sources();
    }

    pub fn model_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(extra) = std::env::var_os("MEMORIA_MODEL_DIR") {
            dirs.extend(std::env::split_paths(&extra));
        }
        dirs.extend(self.cfg.models.dirs.iter().cloned());
        if let Some(p) = &self.paths {
            dirs.push(p.models_dir());
        }
        dirs
    }

    pub fn refresh_models(&mut self) {
        let manifest = ModelManifest::embedded();
        let dirs = self.model_dirs();
        let active_id = self.cfg.asr.model.clone();
        let mut rows = Vec::new();
        for spec in manifest.models {
            let installed = model_present(&spec, &dirs);
            let active = active_id == spec.id;
            rows.push(ModelRow {
                spec,
                installed,
                active,
            });
        }
        self.models = rows;
    }

    pub fn reload_config(&mut self) {
        let Some(p) = &self.paths else { return };
        match Config::load(p.system_config().as_deref(), &p.config_file()) {
            Ok(l) => {
                self.cfg = l.config;
                self.system_keys = l.system_keys;
                self.user_keys = l.user_keys;
                self.config_error = None;
                self.refresh_models();
            }
            Err(e) => self.config_error = Some(e.to_string()),
        }
    }

    pub fn set_user(&mut self, key: &str, value: toml_edit::Item) {
        let Some(p) = &self.paths else {
            self.status = Some("preview: changes are not written".into());
            return;
        };
        match memoria_core::config::set_user_value(&p.config_file(), key, value) {
            Ok(()) => {
                self.reload_config();
                if let Some(err) = &self.config_error {
                    self.status = Some(err.clone());
                }
                // Tell a running engine to pick up config changes.
                if let Some(eng) = &self.engine {
                    let _ = eng.request(Request::Reload);
                }
            }
            Err(e) => self.status = Some(e.to_string()),
        }
    }

    pub fn set_bool(&mut self, key: &str, value: bool) {
        // Update local state immediately for responsiveness, then persist.
        match key {
            "general.trailing_space" => self.cfg.general.trailing_space = value,
            "cleanup.fillers" => self.cfg.cleanup.fillers = value,
            "insertion.restore_clipboard" => self.cfg.insertion.restore_clipboard = value,
            "insertion.focus_guard" => self.cfg.insertion.focus_guard = value,
            "cleanup.commands" => self.cfg.cleanup.commands = value,
            "llm.enabled" => self.cfg.llm.enabled = value,
            "general.dry_run" => self.cfg.general.dry_run = value,
            "history.enabled" => self.cfg.history.enabled = value,
            "general.onboarded" => self.cfg.general.onboarded = value,
            _ => {}
        }
        self.set_user(key, toml_edit::value(value));
    }

    pub fn set_str(&mut self, key: &str, value: &str) {
        match key {
            "general.language" => self.cfg.general.language = value.to_string(),
            "general.mode" => {
                self.cfg.general.mode = if value == "push_to_talk" {
                    memoria_core::config::DictationMode::PushToTalk
                } else {
                    memoria_core::config::DictationMode::Toggle
                }
            }
            "audio.input" => self.cfg.audio.input = value.to_string(),
            "asr.model" => self.cfg.asr.model = value.to_string(),
            "insertion.method" => {
                self.cfg.insertion.method = match value {
                    "type" => InsertionMethod::Type,
                    "paste" => InsertionMethod::Paste,
                    _ => InsertionMethod::Auto,
                }
            }
            "insertion.unknown_focus" => {
                self.cfg.insertion.unknown_focus = if value == "type" {
                    UnknownFocus::Type
                } else {
                    UnknownFocus::Paste
                }
            }
            "insertion.newlines" => {
                self.cfg.insertion.newlines = if value == "space" {
                    NewlineMode::Space
                } else {
                    NewlineMode::Preserve
                }
            }
            "insertion.non_ascii" => {
                self.cfg.insertion.non_ascii = if value == "type" {
                    NonAsciiMode::Type
                } else {
                    NonAsciiMode::Paste
                }
            }
            "history.retention_days" => {
                if let Ok(n) = value.parse::<u32>() {
                    self.cfg.history.retention_days = n
                }
            }
            _ => {}
        }
        self.set_user(key, toml_edit::value(value));
    }

    pub fn request(&self, req: Request) -> Response {
        match &self.engine {
            Some(e) => e.request(req),
            None => Response::error("not running (preview mode)", 1),
        }
    }

    pub fn format_ts(&self, ts: i64) -> String {
        memoria_platform::time::format_local(ts)
    }

    pub fn copy_text(&mut self, text: &str) {
        match memoria_insert::copy_to_clipboard(text) {
            Ok(()) => self.status = Some("Copied to clipboard".into()),
            Err(e) => self.status = Some(e),
        }
    }

    pub fn start_download(&mut self, spec: ModelSpec) {
        let (Some(paths), Some(handle)) = (self.paths.clone(), self.app_handle.clone()) else {
            self.status = Some("preview: downloads are disabled".into());
            return;
        };
        if self.downloading.is_some() {
            return;
        }
        let id = spec.id.clone();
        self.downloading = Some((id.clone(), "Downloading".into()));
        let models_dir = paths.models_dir();
        let handle2 = handle.clone();
        std::thread::spawn(move || {
            let result = memoria_models::install(&spec, &models_dir);
            handle2.update(move |s, _| {
                s.downloading = None;
                match result {
                    Ok(_) => {
                        s.status = Some("Model installed".into());
                        s.refresh_models();
                    }
                    Err(e) => {
                        s.status = Some(e.to_string());
                    }
                }
            });
        });
    }

    pub fn remove_model(&mut self, spec: ModelSpec) {
        let Some(paths) = &self.paths else {
            self.status = Some("preview: changes are not written".into());
            return;
        };
        let user_dir = paths.models_dir();
        let mut removed = false;
        let candidates = [
            user_dir.join(format!("{}.bin", spec.id)),
            user_dir.join(&spec.id),
        ];
        for c in &candidates {
            if c.exists() && c.starts_with(&user_dir) {
                let r = if c.is_dir() {
                    std::fs::remove_dir_all(c)
                } else {
                    std::fs::remove_file(c)
                };
                match r {
                    Ok(()) => removed = true,
                    Err(e) => self.status = Some(e.to_string()),
                }
            }
        }
        if self.cfg.asr.model == spec.id && removed {
            let default = self
                .models
                .iter()
                .find(|m| m.active && m.spec.id != spec.id)
                .map(|m| m.spec.id.clone());
            if let Some(id) = default {
                self.set_str("asr.model", &id);
            }
        }
        if removed {
            self.status = Some("Model removed".into());
            self.refresh_models();
        } else if self.status.is_none() {
            self.status = Some("Model is installed from a read-only location".into());
        }
    }

    pub fn delete_history(&mut self, id: i64) {
        if let Some(eng) = &self.engine {
            if let Ok(h) = eng.history().lock()
                && let Err(e) = h.delete(id)
            {
                self.status = Some(e.to_string());
            }
            self.refresh_history();
        }
    }

    pub fn clear_history(&mut self) {
        if let Some(eng) = &self.engine {
            if let Ok(h) = eng.history().lock()
                && let Err(e) = h.clear()
            {
                self.status = Some(e.to_string());
            }
            self.refresh_history();
        }
        self.clear_armed = false;
        self.status = Some("History cleared".into());
    }

    fn write_list(
        &mut self,
        key: &str,
        entries: Vec<(&'static str, String)>,
        second_key: &'static str,
        pairs: Vec<(&str, &str)>,
    ) {
        let mut arr = toml_edit::Array::new();
        for (a, b) in pairs {
            let mut t = toml_edit::InlineTable::new();
            t.insert(entries[0].0, a.to_string().into());
            t.insert(second_key, b.to_string().into());
            arr.push(toml_edit::Value::InlineTable(t));
        }
        self.set_user(key, toml_edit::Item::Value(toml_edit::Value::Array(arr)));
    }

    pub fn add_dictionary(&mut self) {
        let from = self.dict_from.text.trim().to_string();
        let to = self.dict_to.text.trim().to_string();
        if from.is_empty() || to.is_empty() {
            self.status = Some("Enter a word and its replacement".into());
            return;
        }
        let mut pairs: Vec<(String, String)> = self
            .cfg
            .cleanup
            .dictionary
            .iter()
            .map(|r| (r.from.clone(), r.to.clone()))
            .collect();
        pairs.push((from, to));
        let refs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        self.write_list(
            "cleanup.dictionary",
            vec![("from", String::new())],
            "to",
            refs,
        );
        self.dict_from = TextEdit::new("");
        self.dict_to = TextEdit::new("");
    }

    pub fn remove_dictionary(&mut self, index: usize) {
        let mut pairs: Vec<(String, String)> = self
            .cfg
            .cleanup
            .dictionary
            .iter()
            .map(|r| (r.from.clone(), r.to.clone()))
            .collect();
        if index < pairs.len() {
            pairs.remove(index);
            let refs: Vec<(&str, &str)> = pairs
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            self.write_list(
                "cleanup.dictionary",
                vec![("from", String::new())],
                "to",
                refs,
            );
        }
    }

    pub fn add_snippet(&mut self) {
        let say = self.snip_say.text.trim().to_string();
        let insert = self.snip_insert.text.clone();
        if say.is_empty() || insert.trim().is_empty() {
            self.status = Some("Enter a phrase and the text to insert".into());
            return;
        }
        let mut pairs: Vec<(String, String)> = self
            .cfg
            .cleanup
            .snippets
            .iter()
            .map(|r| (r.say.clone(), r.insert.clone()))
            .collect();
        pairs.push((say, insert));
        let refs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        self.write_list(
            "cleanup.snippets",
            vec![("say", String::new())],
            "insert",
            refs,
        );
        self.snip_say = TextEdit::new("");
        self.snip_insert = TextEdit::new("");
    }

    pub fn set_per_app(&mut self, method: InsertionMethod) {
        let id = self.per_app_id.text.trim().to_string();
        if id.is_empty() {
            self.status = Some("Enter an app id".into());
            return;
        }
        let mut table = toml_edit::InlineTable::new();
        for (k, v) in &self.cfg.insertion.per_app {
            if k != &id {
                table.insert(k, method_str(*v).into());
            }
        }
        table.insert(&id, method_str(method).into());
        self.set_user(
            "insertion.per_app",
            toml_edit::Item::Value(toml_edit::Value::InlineTable(table)),
        );
        self.per_app_id = TextEdit::new("");
    }

    pub fn remove_per_app(&mut self, id: &str) {
        let mut table = toml_edit::InlineTable::new();
        for (k, v) in &self.cfg.insertion.per_app {
            if k != id {
                table.insert(k, method_str(*v).into());
            }
        }
        self.set_user(
            "insertion.per_app",
            toml_edit::Item::Value(toml_edit::Value::InlineTable(table)),
        );
    }

    pub fn remove_snippet(&mut self, index: usize) {
        let mut pairs: Vec<(String, String)> = self
            .cfg
            .cleanup
            .snippets
            .iter()
            .map(|r| (r.say.clone(), r.insert.clone()))
            .collect();
        if index < pairs.len() {
            pairs.remove(index);
            let refs: Vec<(&str, &str)> = pairs
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            self.write_list(
                "cleanup.snippets",
                vec![("say", String::new())],
                "insert",
                refs,
            );
        }
    }
}

fn method_str(m: InsertionMethod) -> &'static str {
    match m {
        InsertionMethod::Auto => "auto",
        InsertionMethod::Type => "type",
        InsertionMethod::Paste => "paste",
    }
}

fn model_present(spec: &ModelSpec, dirs: &[PathBuf]) -> bool {
    match spec.engine {
        memoria_core::models::Engine::Whisper | memoria_core::models::Engine::ParakeetGgml => {
            memoria_core::models::find_model_file(dirs, spec).is_some()
        }
        memoria_core::models::Engine::ParakeetOnnx => dirs.iter().any(|d| {
            let dir = d.join(&spec.id);
            (dir.join("encoder-model.int8.onnx").exists()
                || dir.join("encoder-model.onnx").exists())
                && dir.join("nemo128.onnx").exists()
                && dir.join("vocab.txt").exists()
        }),
    }
}
