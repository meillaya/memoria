//! The fork's settings keys: deterministic rules, local LLM cleanup, and
//! Linux insertion policy.

use super::{Key, Kind, key};

pub(crate) const MEMORIA_KEYS: &[Key] = &[
    key(
        "dictation_processing.rules.enabled",
        Kind::Bool,
        "Memoria: run the deterministic rules (commands, snippets, dictionary, fillers and whitespace)",
    ),
    key(
        "dictation_processing.rules.commands",
        Kind::Bool,
        "Memoria rules: spoken commands such as new line, all caps and scratch that",
    ),
    key(
        "dictation_processing.rules.fillers",
        Kind::Bool,
        "Memoria rules: remove filler words from dictations",
    ),
    key(
        "dictation_processing.rules.trailing_space",
        Kind::Bool,
        "Memoria rules: add a trailing space to each dictation",
    ),
    key(
        "dictation_processing.rules.newlines",
        Kind::Choice(&["preserve", "space"]),
        "Memoria rules: keep line breaks or replace them with spaces",
    ),
    key(
        "dictation_processing.rules.dictionary",
        Kind::Json,
        "Memoria rules: whole-word dictionary replacements, as a JSON array of {from,to}",
    ),
    key(
        "dictation_processing.rules.snippets",
        Kind::Json,
        "Memoria rules: spoken snippets, as a JSON array of {say,insert}",
    ),
    key(
        "dictation_processing.llm_cleanup.enabled",
        Kind::Bool,
        "Memoria: clean dictations with a local OpenAI-compatible LLM",
    ),
    key(
        "dictation_processing.llm_cleanup.endpoint",
        Kind::Text,
        "Memoria: loopback OpenAI-compatible chat-completions endpoint",
    ),
    key(
        "dictation_processing.llm_cleanup.model",
        Kind::Text,
        "Memoria: local LLM model name",
    ),
    key(
        "dictation_processing.llm_cleanup.timeout_ms",
        Kind::Integer {
            min: 250,
            max: 30_000,
        },
        "Memoria: local LLM request timeout in milliseconds",
    ),
    key(
        "dictation_processing.llm_cleanup.prompt",
        Kind::Text,
        "Memoria: optional local LLM system prompt override",
    ),
    key(
        "insertion.enabled",
        Kind::Bool,
        "Memoria: run Linux insertion policy (terminal copy-only, focus guard, per-app methods)",
    ),
    key(
        "insertion.terminal_copy_only",
        Kind::Bool,
        "Memoria insertion: copy instead of pasting in terminal apps (Linux)",
    ),
    key(
        "insertion.focus_guard",
        Kind::Bool,
        "Memoria insertion: copy instead of pasting when focus changed (Linux)",
    ),
    key(
        "insertion.methods",
        Kind::Json,
        "Memoria insertion: app id or name mapped to auto, type, paste or copy (Linux), as JSON",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_memoria_key_is_listed_once() {
        let mut names: Vec<_> = MEMORIA_KEYS.iter().map(|key| key.key).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), MEMORIA_KEYS.len());
        assert!(names.contains(&"dictation_processing.rules.enabled"));
        assert!(names.contains(&"insertion.methods"));
    }
}
