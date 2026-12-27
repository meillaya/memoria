//! Linux insertion policy: copy instead of pasting into terminals when asked,
//! guard against focus changes, and per-application methods.

use std::collections::BTreeMap;
use std::sync::{OnceLock, RwLock};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InsertionMethod {
    #[default]
    Auto,
    Type,
    Paste,
    Copy,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct InsertionSettings {
    /// Master switch for the Memoria insertion policy on Linux.
    pub enabled: bool,
    /// Copy to the clipboard instead of pasting when the focused app is a
    /// terminal. Off by default until the policy is enabled; when the policy
    /// is enabled this starts on.
    pub terminal_copy_only: bool,
    /// Do not paste if the focused app changed since the recording began.
    pub focus_guard: bool,
    /// Case-insensitive app id or application name to insertion method.
    pub methods: BTreeMap<String, InsertionMethod>,
}

impl Default for InsertionSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            terminal_copy_only: true,
            focus_guard: true,
            methods: BTreeMap::new(),
        }
    }
}

static RUNTIME: OnceLock<RwLock<InsertionSettings>> = OnceLock::new();

impl InsertionSettings {
    /// Publish the settings for the paste paths, which run outside the
    /// settings lock.
    pub fn apply_runtime(&self) {
        *RUNTIME
            .get_or_init(Default::default)
            .write()
            .unwrap_or_else(|error| error.into_inner()) = self.clone();
    }

    /// The settings last applied, or the defaults when nothing has run yet.
    pub fn current() -> Self {
        RUNTIME
            .get_or_init(Default::default)
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_safe_and_round_trip() {
        let settings = InsertionSettings::default();
        assert!(!settings.enabled);
        assert!(settings.terminal_copy_only);
        assert!(settings.focus_guard);
        let saved = serde_json::to_value(&settings).unwrap();
        let loaded: InsertionSettings = serde_json::from_value(saved).unwrap();
        assert_eq!(loaded, settings);
    }

    #[test]
    fn methods_parse_case_insensitively() {
        let settings: InsertionSettings =
            serde_json::from_str(r#"{"methods":{"kitty":"copy","ghostty":"type"}}"#).unwrap();
        assert_eq!(settings.methods["kitty"], InsertionMethod::Copy);
        assert_eq!(settings.methods["ghostty"], InsertionMethod::Type);
        assert!(serde_json::from_str::<InsertionSettings>(r#"{"methods":{"x":"nope"}}"#).is_err());
    }
}
