//! Configuration schema, defaults, layered loading and validation.
//!
//! Precedence (lowest to highest): built-in defaults < system layer
//! (`MEMORIA_SYSTEM_CONFIG`, set by the Nix module) < user `config.toml`
//! (written by the settings UI) < environment overrides < CLI flags (applied by
//! callers). Every layer is a TOML table merged key-by-key; provenance of the
//! system and user layers is retained so the UI can mark managed values.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{MemoriaError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DictationMode {
    #[default]
    Toggle,
    PushToTalk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InsertionMethod {
    #[default]
    Auto,
    Type,
    Paste,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UnknownFocus {
    #[default]
    Paste,
    Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NewlineMode {
    #[default]
    Preserve,
    Space,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NonAsciiMode {
    #[default]
    Paste,
    Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ComputeMode {
    #[default]
    Auto,
    Cpu,
    Gpu,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    /// "en", "auto", or a Whisper language code.
    pub language: String,
    pub mode: DictationMode,
    pub launch_at_login: bool,
    pub trailing_space: bool,
    /// Transcribe and record history, but never inject text (practice mode /
    /// host acceptance tests).
    pub dry_run: bool,
    /// First-run setup has been completed (set by the onboarding screen).
    pub onboarded: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            language: "en".into(),
            mode: DictationMode::Toggle,
            launch_at_login: false,
            trailing_space: true,
            dry_run: false,
            onboarded: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    /// macOS global shortcut for toggle, e.g. "Ctrl+Alt+Space". Linux uses a
    /// compositor keybinding that invokes `memoria toggle`.
    pub toggle: String,
    /// macOS push-to-talk chord.
    pub push_to_talk: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            toggle: "Ctrl+Alt+Space".into(),
            push_to_talk: "Ctrl+Alt+Shift+Space".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    /// "default" or a PipeWire/CoreAudio source name.
    pub input: String,
    /// Stop automatically after this much trailing silence. 0 disables.
    pub silence_stop_ms: u32,
    pub max_utterance_seconds: u32,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            input: "default".into(),
            silence_stop_ms: 0,
            max_utterance_seconds: 600,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VadConfig {
    pub frame_ms: u32,
    pub threshold_dbfs: f32,
    pub margin_db: f32,
    pub max_boost_db: f32,
    pub pre_roll_ms: u32,
    pub tail_ms: u32,
    pub min_utterance_ms: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            frame_ms: 20,
            threshold_dbfs: -45.0,
            margin_db: 12.0,
            max_boost_db: 10.0,
            pre_roll_ms: 300,
            tail_ms: 300,
            min_utterance_ms: 300,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AsrConfig {
    /// Manifest id or an explicit model path.
    pub model: String,
    pub compute: ComputeMode,
    /// 0 = auto.
    pub threads: u32,
}

impl Default for AsrConfig {
    fn default() -> Self {
        Self {
            model: "parakeet-tdt-v3-int8".into(),
            compute: ComputeMode::Auto,
            threads: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InsertionConfig {
    pub method: InsertionMethod,
    pub restore_clipboard: bool,
    pub focus_guard: bool,
    pub unknown_focus: UnknownFocus,
    pub newlines: NewlineMode,
    pub non_ascii: NonAsciiMode,
    /// Per-application override, keyed by app id (Linux) or bundle id (macOS).
    pub per_app: BTreeMap<String, InsertionMethod>,
}

impl Default for InsertionConfig {
    fn default() -> Self {
        Self {
            method: InsertionMethod::Auto,
            restore_clipboard: true,
            focus_guard: true,
            unknown_focus: UnknownFocus::Paste,
            newlines: NewlineMode::Preserve,
            non_ascii: NonAsciiMode::Paste,
            per_app: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Replacement {
    #[serde(rename = "from")]
    pub from: String,
    #[serde(rename = "to")]
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snippet {
    pub say: String,
    pub insert: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanupConfig {
    pub fillers: bool,
    pub commands: bool,
    pub dictionary: Vec<Replacement>,
    pub snippets: Vec<Snippet>,
}

impl Default for CleanupConfig {
    fn default() -> Self {
        Self {
            fillers: false,
            commands: true,
            dictionary: Vec::new(),
            snippets: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryConfig {
    pub enabled: bool,
    pub retention_days: u32,
    pub store_audio: bool,
}

impl Default for HistoryConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            retention_days: 30,
            store_audio: false,
        }
    }
}

/// Optional local cleanup through an OpenAI-compatible chat completions
/// endpoint. The endpoint is restricted to loopback addresses so the transcript
/// never leaves the machine.
pub const DEFAULT_LLM_ENDPOINT: &str = "http://127.0.0.1:11434/v1/chat/completions";
pub const DEFAULT_LLM_MODEL: &str = "qwen2.5:3b";
pub const DEFAULT_LLM_TIMEOUT_MS: u32 = 4000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LlmConfig {
    pub enabled: bool,
    /// Model name served by the local endpoint (e.g. an Ollama model tag).
    pub model: String,
    /// OpenAI-compatible `/v1/chat/completions` URL; must be loopback http.
    pub endpoint: String,
    /// Total request timeout; on timeout/failure the rule-cleaned text is used.
    pub timeout_ms: u32,
    /// Optional system prompt override; empty uses the built-in cleanup prompt.
    pub prompt: String,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            model: DEFAULT_LLM_MODEL.to_string(),
            endpoint: DEFAULT_LLM_ENDPOINT.to_string(),
            timeout_ms: DEFAULT_LLM_TIMEOUT_MS,
            prompt: String::new(),
        }
    }
}

/// True when `endpoint` is an `http://` URL whose host is loopback
/// (`127.0.0.1`, `localhost` or `[::1]`). Rejects userinfo, remote hosts,
/// other schemes and empty/malformed URLs.
pub fn llm_endpoint_is_loopback(endpoint: &str) -> bool {
    let Some(rest) = endpoint.strip_prefix("http://") else {
        return false;
    };
    let Some(authority) = rest.split('/').next() else {
        return false;
    };
    if authority.is_empty()
        || authority.contains('@')
        || authority.contains('?')
        || authority.contains('#')
    {
        return false;
    }
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        match bracketed.split_once(']') {
            Some((h, tail)) if tail.is_empty() || tail.starts_with(':') => h,
            _ => return false,
        }
    } else {
        authority.split(':').next().unwrap_or("")
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct ModelsConfig {
    /// Extra model search directories (Nix sets these, or the user adds paths).
    pub dirs: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub general: GeneralConfig,
    pub hotkey: HotkeyConfig,
    pub audio: AudioConfig,
    pub vad: VadConfig,
    pub asr: AsrConfig,
    pub insertion: InsertionConfig,
    pub cleanup: CleanupConfig,
    pub history: HistoryConfig,
    pub llm: LlmConfig,
    pub models: ModelsConfig,
}

/// Provenance of a loaded configuration.
#[derive(Debug, Clone, Default)]
pub struct LoadedConfig {
    pub config: Config,
    /// Dotted keys set in the system layer (Nix-managed).
    pub system_keys: BTreeSet<String>,
    /// Dotted keys set in the user layer.
    pub user_keys: BTreeSet<String>,
    /// Dotted keys overridden by environment variables.
    pub env_keys: BTreeSet<String>,
    pub system_path: Option<PathBuf>,
    pub user_path: Option<PathBuf>,
}

pub const ENV_SYSTEM_CONFIG: &str = "MEMORIA_SYSTEM_CONFIG";
pub const ENV_CONFIG_DIR: &str = "MEMORIA_CONFIG_DIR";

impl Config {
    /// Load defaults + system + user + environment. A missing user file is not
    /// an error; a missing system file referenced by the env var is an error
    /// (Nix wiring would be broken).
    pub fn load(system: Option<&Path>, user: &Path) -> Result<LoadedConfig> {
        Self::load_with_env(system, user, |k| std::env::var(k).ok())
    }

    pub fn load_with_env<F>(system: Option<&Path>, user: &Path, env: F) -> Result<LoadedConfig>
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut merged = toml::Value::Table(toml::Table::new());
        let mut loaded = LoadedConfig::default();

        if let Some(sys) = system {
            let text = std::fs::read_to_string(sys).map_err(|e| MemoriaError::Config {
                path: sys.to_path_buf(),
                message: format!("cannot read system config: {e}"),
            })?;
            let val: toml::Value = toml::from_str(&text).map_err(|e| MemoriaError::Config {
                path: sys.to_path_buf(),
                message: e.to_string(),
            })?;
            collect_keys(&val, "", &mut loaded.system_keys);
            merge_values(&mut merged, &val);
            loaded.system_path = Some(sys.to_path_buf());
        }

        if user.exists() {
            let text = std::fs::read_to_string(user).map_err(|e| MemoriaError::Config {
                path: user.to_path_buf(),
                message: format!("cannot read user config: {e}"),
            })?;
            let val: toml::Value = toml::from_str(&text).map_err(|e| MemoriaError::Config {
                path: user.to_path_buf(),
                message: e.to_string(),
            })?;
            collect_keys(&val, "", &mut loaded.user_keys);
            merge_values(&mut merged, &val);
            loaded.user_path = Some(user.to_path_buf());
        }

        let config: Config =
            merged
                .try_into()
                .map_err(|e: toml::de::Error| MemoriaError::Config {
                    path: user.to_path_buf(),
                    message: e.to_string(),
                })?;

        let mut config = config;
        apply_env(&mut config, &env, &mut loaded.env_keys);
        config.validate().map_err(|message| MemoriaError::Config {
            path: user.to_path_buf(),
            message,
        })?;
        loaded.config = config;
        Ok(loaded)
    }

    /// Validate the merged configuration. Returns a human-readable message.
    pub fn validate(&self) -> std::result::Result<(), String> {
        if self.general.language.trim().is_empty() {
            return Err("general.language must not be empty (use \"en\" or \"auto\")".into());
        }
        if self.hotkey.toggle.trim().is_empty() {
            return Err("hotkey.toggle must not be empty".into());
        }
        if self.audio.max_utterance_seconds == 0 || self.audio.max_utterance_seconds > 3600 {
            return Err("audio.max_utterance_seconds must be between 1 and 3600".into());
        }
        if !(10..=2000).contains(&self.vad.frame_ms) {
            return Err("vad.frame_ms must be between 10 and 2000".into());
        }
        if !(-90.0..=0.0).contains(&self.vad.threshold_dbfs) {
            return Err("vad.threshold_dbfs must be between -90 and 0".into());
        }
        if self.vad.margin_db < 0.0 || self.vad.max_boost_db < 0.0 {
            return Err("vad.margin_db and vad.max_boost_db must not be negative".into());
        }
        if self.audio.silence_stop_ms > 10_000 {
            return Err("audio.silence_stop_ms must be 0 (off) or at most 10000".into());
        }
        if self.asr.threads > 64 {
            return Err("asr.threads must be 0 (auto) or at most 64".into());
        }
        if self.history.retention_days == 0 || self.history.retention_days > 3650 {
            return Err("history.retention_days must be between 1 and 3650".into());
        }
        if !(500..=30_000).contains(&self.llm.timeout_ms) {
            return Err("llm.timeout_ms must be between 500 and 30000".into());
        }
        if self.llm.enabled {
            if self.llm.model.trim().is_empty() {
                return Err("llm.model must name a model served by the local endpoint".into());
            }
            if !llm_endpoint_is_loopback(&self.llm.endpoint) {
                return Err(
                    "llm.endpoint must be a loopback http:// URL (127.0.0.1, localhost or [::1]); remote endpoints are not allowed".into(),
                );
            }
        }
        if self.history.store_audio {
            return Err("history.store_audio is not supported; audio is never stored".into());
        }
        for app in self.insertion.per_app.keys() {
            if app.trim().is_empty() {
                return Err("insertion.per_app keys must be non-empty app ids".into());
            }
        }
        for r in &self.cleanup.dictionary {
            if r.from.trim().is_empty() {
                return Err("cleanup.dictionary entries need a non-empty `from`".into());
            }
        }
        for s in &self.cleanup.snippets {
            if s.say.trim().is_empty() {
                return Err("cleanup.snippets entries need a non-empty `say`".into());
            }
        }
        Ok(())
    }
}

fn merge_values(base: &mut toml::Value, over: &toml::Value) {
    match (base, over) {
        (toml::Value::Table(b), toml::Value::Table(o)) => {
            for (k, v) in o {
                match b.get_mut(k) {
                    Some(existing) => merge_values(existing, v),
                    None => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, o) => *b = o.clone(),
    }
}

fn collect_keys(v: &toml::Value, prefix: &str, out: &mut BTreeSet<String>) {
    match v {
        toml::Value::Table(t) => {
            for (k, v) in t {
                let p = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                collect_keys(v, &p, out);
            }
        }
        _ => {
            if !prefix.is_empty() {
                out.insert(prefix.to_string());
            }
        }
    }
}

fn apply_env<F>(cfg: &mut Config, env: &F, keys: &mut BTreeSet<String>)
where
    F: Fn(&str) -> Option<String>,
{
    if let Some(v) = env("MEMORIA_MODEL") {
        cfg.asr.model = v;
        keys.insert("asr.model".into());
    }
    if let Some(v) = env("MEMORIA_LANGUAGE") {
        cfg.general.language = v;
        keys.insert("general.language".into());
    }
    if let Some(v) = env("MEMORIA_INPUT") {
        cfg.audio.input = v;
        keys.insert("audio.input".into());
    }
    if let Some(v) = env("MEMORIA_COMPUTE") {
        cfg.asr.compute = match v.to_ascii_lowercase().as_str() {
            "cpu" => ComputeMode::Cpu,
            "gpu" => ComputeMode::Gpu,
            _ => ComputeMode::Auto,
        };
        keys.insert("asr.compute".into());
    }
    if let Some(v) = env("MEMORIA_MODE") {
        cfg.general.mode = match v.to_ascii_lowercase().as_str() {
            "push_to_talk" | "ptt" => DictationMode::PushToTalk,
            _ => DictationMode::Toggle,
        };
        keys.insert("general.mode".into());
    }
    if let Some(v) = env("MEMORIA_INSERTION_METHOD") {
        cfg.insertion.method = match v.to_ascii_lowercase().as_str() {
            "type" => InsertionMethod::Type,
            "paste" => InsertionMethod::Paste,
            _ => InsertionMethod::Auto,
        };
        keys.insert("insertion.method".into());
    }
}

/// Set a dotted key in the user config file, preserving comments and unrelated
/// keys. Creates the parent directory (0700) and writes atomically (0600).
pub fn set_user_value(path: &Path, dotted_key: &str, item: toml_edit::Item) -> Result<()> {
    let mut doc = if path.exists() {
        let text = std::fs::read_to_string(path).map_err(|e| MemoriaError::Config {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        text.parse::<toml_edit::DocumentMut>()
            .map_err(|e| MemoriaError::Config {
                path: path.to_path_buf(),
                message: format!("invalid TOML: {e}"),
            })?
    } else {
        toml_edit::DocumentMut::new()
    };

    let parts: Vec<&str> = dotted_key.split('.').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return Err(MemoriaError::Config {
            path: path.to_path_buf(),
            message: "empty key".into(),
        });
    }
    let mut table = doc.as_table_mut();
    for part in &parts[..parts.len() - 1] {
        if !table.contains_key(part) {
            table.insert(part, toml_edit::Item::Table(toml_edit::Table::new()));
        }
        let next = table.get_mut(part).ok_or_else(|| MemoriaError::Config {
            path: path.to_path_buf(),
            message: format!("{part} is not a table"),
        })?;
        table = next.as_table_mut().ok_or_else(|| MemoriaError::Config {
            path: path.to_path_buf(),
            message: format!("{part} is not a table"),
        })?;
    }
    table[parts[parts.len() - 1]] = item;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    let tmp = path.with_extension(format!("toml.tmp.{}", std::process::id()));
    std::fs::write(&tmp, doc.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Replace a user config file atomically (used by "Reset to defaults").
pub fn write_user_file(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("toml.tmp.{}", std::process::id()));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn defaults_are_valid() {
        Config::default().validate().unwrap();
    }

    #[test]
    fn layers_merge_and_record_provenance() {
        let dir = tempfile::tempdir().unwrap();
        let sys = write(
            dir.path(),
            "system.toml",
            "[general]\nlanguage = \"en\"\ntrailing_space = false\n[asr]\nmodel = \"system-model\"\n",
        );
        let user = write(dir.path(), "user.toml", "[general]\nlanguage = \"de\"\n");
        let loaded = Config::load(Some(&sys), &user).unwrap();
        assert_eq!(loaded.config.general.language, "de");
        assert!(!loaded.config.general.trailing_space);
        assert_eq!(loaded.config.asr.model, "system-model");
        assert!(loaded.system_keys.contains("general.trailing_space"));
        assert!(loaded.user_keys.contains("general.language"));
    }

    #[test]
    fn env_overrides_user_and_records() {
        let dir = tempfile::tempdir().unwrap();
        let user = write(dir.path(), "user.toml", "[general]\nlanguage = \"de\"\n");
        let env = |k: &str| {
            if k == "MEMORIA_LANGUAGE" {
                Some("fr".to_string())
            } else {
                None
            }
        };
        let loaded = Config::load_with_env(None, &user, env).unwrap();
        assert_eq!(loaded.config.general.language, "fr");
        assert!(loaded.env_keys.contains("general.language"));
    }

    #[test]
    fn invalid_values_are_rejected_with_location() {
        let dir = tempfile::tempdir().unwrap();
        let user = write(dir.path(), "user.toml", "[vad]\nthreshold_dbfs = 5.0\n");
        let err = Config::load(None, &user).unwrap_err();
        assert!(err.to_string().contains("threshold_dbfs"));
    }

    #[test]
    fn set_user_value_preserves_comments_and_other_keys() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config.toml");
        std::fs::write(&user, "# keep me\n[general]\nlanguage = \"en\"\n").unwrap();
        set_user_value(&user, "general.language", toml_edit::value("de")).unwrap();
        set_user_value(&user, "asr.model", toml_edit::value("m")).unwrap();
        let text = std::fs::read_to_string(&user).unwrap();
        assert!(text.contains("# keep me"));
        assert!(text.contains("language = \"de\""));
        assert!(text.contains("[asr]"));
        let loaded = Config::load(None, &user).unwrap();
        assert_eq!(loaded.config.general.language, "de");
        assert_eq!(loaded.config.asr.model, "m");
    }

    #[test]
    fn unsupported_knobs_are_rejected_loudly() {
        let mut c = Config::default();
        c.history.store_audio = true;
        assert!(c.validate().unwrap_err().contains("never stored"));
    }

    #[test]
    fn llm_config_requires_loopback_and_model() {
        let mut c = Config::default();
        assert!(!c.llm.enabled);
        c.llm.enabled = true;
        assert!(c.validate().is_ok(), "defaults are valid when enabled");
        c.llm.model = "  ".into();
        assert!(c.validate().unwrap_err().contains("llm.model"));
        c.llm.model = "qwen2.5:3b".into();
        for bad in [
            "http://192.168.1.20:11434/v1/chat/completions",
            "http://example.com:11434/v1/chat/completions",
            "https://127.0.0.1:11434/v1/chat/completions",
            "http://user@127.0.0.1:11434/v1/chat/completions",
            "http://127.0.0.1.evil.test/v1/chat/completions",
            "ftp://127.0.0.1/x",
            "",
        ] {
            c.llm.endpoint = bad.into();
            let err = c.validate().unwrap_err();
            assert!(err.contains("loopback"), "{bad}: {err}");
        }
        for good in [
            "http://127.0.0.1:11434/v1/chat/completions",
            "http://localhost:8080/v1/chat/completions",
            "http://[::1]:11434/v1/chat/completions",
        ] {
            c.llm.endpoint = good.into();
            assert!(c.validate().is_ok(), "{good}");
        }
        c.llm.timeout_ms = 100;
        assert!(c.validate().unwrap_err().contains("timeout_ms"));
    }

    #[test]
    fn missing_system_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = Config::load(
            Some(&dir.path().join("nope.toml")),
            &dir.path().join("u.toml"),
        )
        .unwrap_err();
        assert!(err.to_string().contains("system config"));
    }
}
