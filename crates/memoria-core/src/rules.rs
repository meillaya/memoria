//! Deterministic post-ASR cleanup: commands, snippets, dictionary, filler
//! removal, newline policy, trailing space. No model is involved here; the
//! rules are byte-for-byte testable.
#![forbid(unsafe_code)]

use regex::{Regex, RegexBuilder};

use crate::config::{CleanupConfig, NewlineMode, Replacement, Snippet};

#[derive(Debug, Clone, PartialEq)]
pub struct CleanupSettings<'a> {
    pub fillers: bool,
    pub commands: bool,
    pub dictionary: &'a [Replacement],
    pub snippets: &'a [Snippet],
    pub trailing_space: bool,
    pub newlines: NewlineMode,
}

impl<'a> From<(&'a CleanupConfig, bool, NewlineMode)> for CleanupSettings<'a> {
    fn from((cfg, trailing_space, newlines): (&'a CleanupConfig, bool, NewlineMode)) -> Self {
        Self {
            fillers: cfg.fillers,
            commands: cfg.commands,
            dictionary: &cfg.dictionary,
            snippets: &cfg.snippets,
            trailing_space,
            newlines,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CleanupOutcome {
    pub text: String,
    /// `scratch that` was spoken: the utterance must not be inserted.
    pub discarded: bool,
    /// Short human-readable list of what changed (for diagnostics/history).
    pub applied: Vec<String>,
}

fn class_char(c: char) -> String {
    match c {
        '\\' | ']' | '^' | '-' => format!("\\{c}"),
        _ => c.to_string(),
    }
}

fn phrase_pattern(phrase: &str) -> String {
    let p = phrase.trim();
    let escaped = regex::escape(p);
    let first_alnum = p.chars().next().is_some_and(|c| c.is_alphanumeric());
    let last = p.chars().last();
    let last_alnum = last.is_some_and(|c| c.is_alphanumeric());
    let mut out = String::new();
    if first_alnum {
        out.push_str(r"\b");
    }
    out.push_str(&escaped);
    if last_alnum {
        out.push_str(r"\b");
    } else if let Some(c) = last {
        // No look-ahead in the regex crate: consume one non-matching trailing
        // character (or end of string) and restore it in the replacement.
        out.push_str(&format!("(?:[^{}]|$)", class_char(c)));
    }
    out
}

fn lookup(
    map: &std::collections::HashMap<String, String>,
    matched: &str,
) -> Option<(String, String)> {
    // A non-alphanumeric phrase boundary consumes one trailing character;
    // split it off, look up the phrase, and re-append it after the replacement.
    let trimmed = matched.trim_end();
    let suffix = matched[trimmed.len()..].to_string();
    if let Some(v) = map.get(&trimmed.to_lowercase()) {
        return Some((v.clone(), suffix));
    }
    let mut chars = trimmed.chars();
    if let Some(last) = chars.next_back() {
        let rest = chars.as_str();
        if let Some(v) = map.get(&rest.trim().to_lowercase()) {
            return Some((v.clone(), format!("{last}{suffix}")));
        }
    }
    None
}

fn phrase_regex(phrase: &str) -> Option<Regex> {
    if phrase.trim().is_empty() {
        return None;
    }
    RegexBuilder::new(&phrase_pattern(phrase))
        .case_insensitive(true)
        .build()
        .ok()
}

fn match_case(matched: &str, replacement: &str) -> String {
    let letters: Vec<char> = matched.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return replacement.to_string();
    }
    let all_upper = letters.iter().all(|c| c.is_uppercase());
    let title = letters[0].is_uppercase() && letters.iter().skip(1).all(|c| !c.is_uppercase());
    if all_upper && letters.len() > 1 {
        return replacement.to_uppercase();
    }
    if title && letters[0].is_uppercase() {
        let mut chars = replacement.chars();
        let mut out = String::new();
        if let Some(c) = chars.next() {
            out.extend(c.to_uppercase());
            out.push_str(chars.as_str());
        }
        return out;
    }
    replacement.to_string()
}

/// Apply the deterministic cleanup pipeline.
pub fn cleanup(raw: &str, settings: &CleanupSettings<'_>) -> CleanupOutcome {
    let mut text = raw.trim().to_string();
    let mut out = CleanupOutcome::default();
    if text.is_empty() {
        return out;
    }

    // 1. Commands (structural, before any word replacement).
    if settings.commands {
        if let Some(re) = phrase_regex("scratch that")
            && re.is_match(&text)
        {
            out.discarded = true;
            out.applied.push("command: scratch that".into());
            return out;
        }
        let mut upper = false;
        if let Some(re) = phrase_regex("all caps")
            && re.is_match(&text)
        {
            text = re.replace_all(&text, "").into_owned();
            upper = true;
            out.applied.push("command: all caps".into());
        }
        for (phrase, replacement) in [("new paragraph", "\n\n"), ("new line", "\n")] {
            if let Some(re) = phrase_regex(phrase)
                && re.is_match(&text)
            {
                text = re.replace_all(&text, replacement).into_owned();
                out.applied.push(format!("command: {phrase}"));
            }
        }
        if upper {
            text = text.to_uppercase();
        }
    }

    // 2. Snippets: one combined regex, longest first, no rescanning of expansions.
    if !settings.snippets.is_empty() {
        let mut pairs: Vec<&Snippet> = settings
            .snippets
            .iter()
            .filter(|s| !s.say.trim().is_empty())
            .collect();
        pairs.sort_by_key(|s| std::cmp::Reverse(s.say.len()));
        let pattern = pairs
            .iter()
            .map(|s| phrase_pattern(&s.say))
            .collect::<Vec<_>>()
            .join("|");
        if let Ok(re) = RegexBuilder::new(&pattern).case_insensitive(true).build() {
            let map: std::collections::HashMap<String, String> = pairs
                .iter()
                .map(|s| (s.say.trim().to_lowercase(), s.insert.clone()))
                .collect();
            let before = text.clone();
            text = re
                .replace_all(&text, |caps: &regex::Captures| {
                    match lookup(&map, &caps[0]) {
                        Some((v, suffix)) => format!("{v}{suffix}"),
                        None => caps[0].to_string(),
                    }
                })
                .into_owned();
            if text != before {
                out.applied.push("snippets".into());
            }
        }
    }

    // 3. Dictionary: whole-word, case-preserving.
    if !settings.dictionary.is_empty() {
        let mut entries: Vec<&Replacement> = settings
            .dictionary
            .iter()
            .filter(|r| !r.from.trim().is_empty())
            .collect();
        entries.sort_by_key(|r| std::cmp::Reverse(r.from.len()));
        let pattern = entries
            .iter()
            .map(|r| phrase_pattern(&r.from))
            .collect::<Vec<_>>()
            .join("|");
        if let Ok(re) = RegexBuilder::new(&pattern).case_insensitive(true).build() {
            let map: std::collections::HashMap<String, String> = entries
                .iter()
                .map(|r| (r.from.trim().to_lowercase(), r.to.clone()))
                .collect();
            let before = text.clone();
            text = re
                .replace_all(&text, |caps: &regex::Captures| {
                    match lookup(&map, &caps[0]) {
                        Some((to, suffix)) => {
                            let base = if suffix.is_empty() {
                                caps[0].to_string()
                            } else {
                                caps[0].trim_end().to_string()
                            };
                            format!("{}{suffix}", match_case(&base, &to))
                        }
                        None => caps[0].to_string(),
                    }
                })
                .into_owned();
            if text != before {
                out.applied.push("dictionary".into());
            }
        }
    }

    // 4. Filler removal (standalone only).
    if settings.fillers
        && let Ok(re) = RegexBuilder::new(r"\b(?:um|uh|er|erm|hmm)\b[,;]?\s*")
            .case_insensitive(true)
            .build()
    {
        let before = text.clone();
        text = re.replace_all(&text, "").into_owned();
        if text != before {
            out.applied.push("fillers".into());
        }
    }

    // 5. Newline policy + whitespace normalization.
    if settings.newlines == NewlineMode::Space {
        text = text.replace('\n', " ");
    } else if let Ok(re) = Regex::new(r"[ \t]*\n[ \t]*") {
        text = re.replace_all(&text, "\n").into_owned();
    }
    if let Ok(re) = Regex::new(r"[ \t]{2,}") {
        text = re.replace_all(&text, " ").into_owned();
    }
    let text = text.trim().to_string();
    if text.is_empty() {
        out.text = String::new();
        return out;
    }

    // 6. Trailing space.
    let mut final_text = text;
    if settings.trailing_space && !final_text.chars().last().is_some_and(|c| c.is_whitespace()) {
        final_text.push(' ');
    }
    out.text = final_text;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CleanupConfig, NewlineMode};
    use regex::Regex;

    fn settings(cfg: &CleanupConfig) -> CleanupSettings<'_> {
        CleanupSettings::from((cfg, false, NewlineMode::Preserve))
    }

    #[test]
    fn empty_input_stays_empty() {
        let cfg = CleanupConfig::default();
        let out = cleanup("   ", &settings(&cfg));
        assert!(out.text.is_empty());
        assert!(!out.discarded);
    }

    #[test]
    fn dictionary_is_whole_word_and_case_preserving() {
        let cfg = CleanupConfig {
            dictionary: vec![
                Replacement {
                    from: "nix os".into(),
                    to: "NixOS".into(),
                },
                Replacement {
                    from: "acme".into(),
                    to: "Acme Corp".into(),
                },
            ],
            ..CleanupConfig::default()
        };
        let out = cleanup("I use nix os and acme. Acme is great.", &settings(&cfg));
        assert_eq!(out.text, "I use NixOS and Acme Corp. Acme Corp is great.");
        assert_eq!(cleanup("acme", &settings(&cfg)).text, "Acme Corp");
        assert_eq!(cleanup("ACME", &settings(&cfg)).text, "ACME CORP");
        // not a substring match
        assert_eq!(cleanup("acmex", &settings(&cfg)).text, "acmex");
    }

    #[test]
    fn snippets_match_longest_and_do_not_rescan_expansions() {
        let cfg = CleanupConfig {
            snippets: vec![
                Snippet {
                    say: "my mail".into(),
                    insert: "mei@example.com".into(),
                },
                Snippet {
                    say: "my mail address".into(),
                    insert: "mei@real.example".into(),
                },
                Snippet {
                    say: "loop".into(),
                    insert: "loop".into(),
                },
            ],
            ..CleanupConfig::default()
        };
        let out = cleanup("send it to my mail address please", &settings(&cfg));
        assert_eq!(out.text, "send it to mei@real.example please");
        assert_eq!(cleanup("my mail", &settings(&cfg)).text, "mei@example.com");
        assert_eq!(cleanup("loop", &settings(&cfg)).text, "loop");
    }

    #[test]
    fn commands_new_paragraph_and_new_line() {
        let cfg = CleanupConfig::default();
        let out = cleanup(
            "First sentence new paragraph second sentence",
            &settings(&cfg),
        );
        assert_eq!(out.text, "First sentence\n\nsecond sentence");
        let out = cleanup("line one new line line two", &settings(&cfg));
        assert_eq!(out.text, "line one\nline two");
    }

    #[test]
    fn scratch_that_discards() {
        let cfg = CleanupConfig::default();
        let out = cleanup("This was wrong scratch that", &settings(&cfg));
        assert!(out.discarded);
        assert!(out.text.is_empty());
        // Without the command it stays literal.
        assert!(cleanup("scratch", &settings(&cfg)).text.contains("scratch"));
    }

    #[test]
    fn all_caps_uppercases_remaining_text() {
        let cfg = CleanupConfig::default();
        let out = cleanup("make this loud all caps", &settings(&cfg));
        assert_eq!(out.text, "MAKE THIS LOUD");
        let out = cleanup("already fine", &settings(&cfg));
        assert_eq!(out.text, "already fine");
    }

    #[test]
    fn commands_can_be_disabled() {
        let cfg = CleanupConfig {
            commands: false,
            ..CleanupConfig::default()
        };
        let out = cleanup("hello new paragraph world", &settings(&cfg));
        assert_eq!(out.text, "hello new paragraph world");
    }

    #[test]
    fn fillers_only_when_enabled_and_standalone() {
        let off = CleanupConfig::default();
        assert_eq!(
            cleanup("um hello there", &settings(&off)).text,
            "um hello there"
        );
        let on = CleanupConfig {
            fillers: true,
            ..CleanupConfig::default()
        };
        assert_eq!(
            cleanup("um, hello uh there hmm", &settings(&on)).text,
            "hello there"
        );
        assert_eq!(
            cleanup("the drummer ums", &settings(&on)).text,
            "the drummer ums"
        );
    }

    #[test]
    fn newline_mode_space_and_trailing_space() {
        let cfg = CleanupConfig::default();
        let s = CleanupSettings::from((&cfg, true, NewlineMode::Space));
        let out = cleanup("one\n\ntwo", &s);
        assert_eq!(out.text, "one two ");
        let s = CleanupSettings::from((&cfg, true, NewlineMode::Preserve));
        assert_eq!(cleanup("one\ntwo", &s).text, "one\ntwo ");
        // no double trailing space when input already ends with whitespace
        assert_eq!(cleanup("done \n", &s).text, "done ");
    }

    #[test]
    fn spaces_are_normalized_without_touching_newlines() {
        let cfg = CleanupConfig::default();
        let out = cleanup("a    b\t\tc\n  d", &settings(&cfg));
        assert_eq!(out.text, "a b c\nd");
    }

    proptest::proptest! {
        #[test]
        fn cleanup_never_panics_and_whitespace_is_clean(raw in ".{0,200}") {
            let cfg = CleanupConfig::default();
            let out = cleanup(&raw, &settings(&cfg));
            if !out.discarded {
                let text = out.text.trim();
                proptest::prop_assert!(!out.text.contains("  "), "double space in {:?}", out.text);
                proptest::prop_assert!(!text.starts_with(' '));
                proptest::prop_assert!(!out.text.ends_with("\n"));
            }
        }
    }

    #[test]
    fn regex_boundaries_handle_punctuation_phrases() {
        let cfg = CleanupConfig {
            dictionary: vec![Replacement {
                from: "c++".into(),
                to: "C++".into(),
            }],
            ..CleanupConfig::default()
        };
        let re = Regex::new(&phrase_pattern("c++")).unwrap();
        assert!(re.is_match("I like c++ a lot"));
        assert!(!re.is_match("c+++"));
        let out = cleanup("I like c++ a lot", &settings(&cfg));
        assert_eq!(out.text, "I like C++ a lot");
    }
}
