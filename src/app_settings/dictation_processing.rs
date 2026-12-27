//! What happens to a dictation's text before it pastes: Global's steps and
//! the modes chosen by application or website.

use serde::{Deserialize, Serialize};

use super::{KeyboardModelChoice, TextReplacement};
use crate::dictation::vocabulary::{VocabularyEntry, serialize_saved};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct DictationProcessingSettings {
    pub default_mode: DictationMode,
    pub modes: Vec<DictationMode>,
    /// Deterministic rules from Memoria: spoken commands, snippets, dictionary
    /// and whitespace handling. Off by default; older settings load with the
    /// defaults below.
    pub rules: TextRules,
    /// Optional loopback-only local LLM cleanup. Off by default.
    pub llm_cleanup: LlmCleanupSettings,
}

impl Default for DictationProcessingSettings {
    fn default() -> Self {
        Self {
            default_mode: DictationMode {
                name: "Global".into(),
                ..Default::default()
            },
            modes: Vec::new(),
            rules: TextRules::default(),
            llm_cleanup: LlmCleanupSettings::default(),
        }
    }
}

/// One whole-word dictionary entry: what the transcription says and what it
/// should become.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct TextRule {
    pub from: String,
    pub to: String,
}

/// One spoken snippet: what the person says and the text to insert.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct TextSnippet {
    pub say: String,
    pub insert: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NewlineMode {
    #[default]
    Preserve,
    Space,
}

impl NewlineMode {
    pub const ALL: [Self; 2] = [Self::Preserve, Self::Space];
}

/// Deterministic text rules for a dictation. The default is off, matching
/// Hex until the rules are enabled; when enabled, spoken commands, fillers
/// and the trailing space start on unless turned off.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct TextRules {
    pub enabled: bool,
    pub commands: bool,
    pub fillers: bool,
    pub trailing_space: bool,
    pub newlines: NewlineMode,
    pub dictionary: Vec<TextRule>,
    pub snippets: Vec<TextSnippet>,
}

impl Default for TextRules {
    fn default() -> Self {
        Self {
            enabled: false,
            commands: true,
            fillers: true,
            trailing_space: true,
            newlines: NewlineMode::Preserve,
            dictionary: Vec::new(),
            snippets: Vec::new(),
        }
    }
}

/// Optional local LLM cleanup through an OpenAI-compatible chat-completions
/// endpoint. The endpoint is validated as loopback before every request.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct LlmCleanupSettings {
    pub enabled: bool,
    pub endpoint: String,
    pub model: String,
    pub timeout_ms: u32,
    pub prompt: String,
}

impl Default for LlmCleanupSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: "http://127.0.0.1:11434/v1/chat/completions".into(),
            model: "qwen2.5:3b".into(),
            timeout_ms: 4_000,
            prompt: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct DictationMode {
    pub name: String,
    pub applications: Vec<String>,
    pub browser_hosts: Vec<String>,
    pub replacements: Vec<TextReplacement>,
    pub transformations: Vec<String>,
    pub post_processing: DictationPostProcessing,
    /// The speech model and language this mode selects while it matches the
    /// foreground app (Labs › Switch model with app). None means don't switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech: Option<KeyboardModelChoice>,
    /// Names heard and spelled here ahead of the shared vocabulary.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        serialize_with = "serialize_saved"
    )]
    pub vocabulary: Vec<VocabularyEntry>,
    /// Rewrite this mode's dictations into plain, neutral wording on this Mac
    /// (Labs › Neutral voice, macOS). Off for every existing mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub neutral_voice: bool,
    /// Restructure this mode's dictations into a short prompt for a coding
    /// agent on this Mac (Labs › Rewrite as a prompt, macOS). Off for every
    /// existing mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prompt_rewrite: bool,
}

/// Persisted OpenCode rewrite settings for one mode.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct DictationPostProcessing {
    pub enabled: bool,
    pub prompt: String,
    /// Optional `provider/model` key from the OpenCode catalog.
    pub model: Option<String>,
    pub variant: Option<String>,
    pub deadline_seconds: u64,
    /// Dictations under this many words paste without the rewrite (Labs ›
    /// Paste short dictations fast). 0, every existing mode's
    /// value, always rewrites.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub skip_under_words: u32,
}

fn is_zero(words: &u32) -> bool {
    *words == 0
}

impl Default for DictationPostProcessing {
    fn default() -> Self {
        Self {
            enabled: false,
            prompt: "Rewrite the transcript into clear, natural text while preserving the speaker's intended meaning.".into(),
            model: None,
            variant: None,
            deadline_seconds: 30,
            skip_under_words: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DictationMode;

    /// A mode saved before Labs › Neutral voice has no field, and loads with
    /// the stage off.
    #[test]
    fn a_mode_without_neutral_voice_loads_it_off() {
        let mode: DictationMode = serde_json::from_str(
            r#"{"name":"Chat","applications":["Slack"],"replacements":[],"transformations":[]}"#,
        )
        .unwrap();
        assert!(!mode.neutral_voice);
        assert!(!mode.prompt_rewrite);
    }

    #[test]
    fn a_mode_keeps_its_short_dictation_cutoff() {
        let mode: DictationMode = serde_json::from_str(
            r#"{"name":"Terminal","post_processing":{"enabled":true,"skip_under_words":30}}"#,
        )
        .unwrap();
        assert_eq!(mode.post_processing.skip_under_words, 30);
        let saved = serde_json::to_value(&mode).unwrap();
        assert_eq!(saved["post_processing"]["skip_under_words"], 30);
        let off = serde_json::to_value(DictationMode::default()).unwrap();
        assert!(off["post_processing"].get("skip_under_words").is_none());
    }

    #[test]
    fn a_mode_keeps_its_prompt_rewrite_choice() {
        let mode: DictationMode =
            serde_json::from_str(r#"{"name":"Terminal","prompt_rewrite":true}"#).unwrap();
        assert!(mode.prompt_rewrite);
        let saved = serde_json::to_value(&mode).unwrap();
        assert_eq!(saved["prompt_rewrite"], true);
        let off = serde_json::to_value(DictationMode::default()).unwrap();
        assert!(off.get("prompt_rewrite").is_none());
    }

    #[test]
    fn a_mode_keeps_its_neutral_voice_choice() {
        let mode: DictationMode =
            serde_json::from_str(r#"{"name":"Chat","neutral_voice":true}"#).unwrap();
        assert!(mode.neutral_voice);
        let saved = serde_json::to_value(&mode).unwrap();
        assert_eq!(saved["neutral_voice"], true);
    }

    /// An off mode writes no key, so an existing settings file isn't
    /// rewritten with `"neutral_voice": false`.
    #[test]
    fn an_off_mode_serializes_without_neutral_voice() {
        let saved = serde_json::to_value(DictationMode::default()).unwrap();
        assert!(saved.get("neutral_voice").is_none());
    }
}
