//! Optional deterministic text rules for dictations: spoken commands,
//! snippets, a whole-word dictionary, and whitespace handling. Ported from
//! Memoria's rule engine so a dictation can be cleaned without a model.

use std::collections::HashMap;

use regex::{Captures, Regex, RegexBuilder};

use crate::app_settings::{NewlineMode, TextRule, TextRules, TextSnippet};

fn class_char(c: char) -> String {
    match c {
        '\\' | ']' | '^' | '-' => format!("\\{c}"),
        _ => c.to_string(),
    }
}

fn phrase_pattern(phrase: &str) -> String {
    let phrase = phrase.trim();
    let escaped = regex::escape(phrase);
    let first_alnum = phrase.chars().next().is_some_and(|c| c.is_alphanumeric());
    let last_alnum = phrase.chars().last().is_some_and(|c| c.is_alphanumeric());
    let mut out = String::new();
    if first_alnum {
        out.push_str(r"\b");
    }
    out.push_str(&escaped);
    if last_alnum {
        out.push_str(r"\b");
    } else if let Some(c) = phrase.chars().last() {
        // There is no look-ahead in the regex crate: consume one trailing
        // character (or the end of the string) and restore it in the
        // replacement.
        out.push_str(&format!("(?:[^{}]|$)", class_char(c)));
    }
    out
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

fn lookup(map: &HashMap<String, String>, matched: &str) -> Option<(String, String)> {
    let trimmed = matched.trim_end();
    let suffix = matched[trimmed.len()..].to_string();
    if let Some(value) = map.get(&trimmed.to_lowercase()) {
        return Some((value.clone(), suffix));
    }
    let mut chars = trimmed.chars();
    if let Some(last) = chars.next_back() {
        let rest = chars.as_str();
        if let Some(value) = map.get(&rest.trim().to_lowercase()) {
            return Some((value.clone(), format!("{last}{suffix}")));
        }
    }
    None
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

/// Whether the dictation asked to be discarded with "scratch that".
pub fn says_scratch_that(transcript: &str) -> bool {
    phrase_regex("scratch that").is_some_and(|re| re.is_match(transcript))
}

/// Removes "all caps" from the transcript and uppercases the rest.
pub fn apply_all_caps(transcript: &str) -> String {
    let Some(re) = phrase_regex("all caps") else {
        return transcript.to_string();
    };
    if !re.is_match(transcript) {
        return transcript.to_string();
    }
    re.replace_all(transcript, "").to_uppercase()
}

fn replace_phrases(
    text: &str,
    entries: impl Iterator<Item = (String, String)>,
    case_preserve: bool,
) -> String {
    let mut entries: Vec<(String, String)> = entries
        .filter(|(from, _)| !from.trim().is_empty())
        .collect();
    entries.sort_by_key(|(from, _)| std::cmp::Reverse(from.len()));
    if entries.is_empty() {
        return text.to_string();
    }
    let pattern = entries
        .iter()
        .map(|(from, _)| phrase_pattern(from))
        .collect::<Vec<_>>()
        .join("|");
    let Ok(re) = RegexBuilder::new(&pattern).case_insensitive(true).build() else {
        return text.to_string();
    };
    let map: HashMap<String, String> = entries
        .iter()
        .map(|(from, to)| (from.trim().to_lowercase(), to.clone()))
        .collect();
    re.replace_all(text, |caps: &Captures| match lookup(&map, &caps[0]) {
        Some((to, suffix)) => {
            if case_preserve {
                let base = if suffix.is_empty() {
                    caps[0].to_string()
                } else {
                    caps[0].trim_end().to_string()
                };
                format!("{}{suffix}", match_case(&base, &to))
            } else {
                format!("{to}{suffix}")
            }
        }
        None => caps[0].to_string(),
    })
    .into_owned()
}

pub fn apply_snippets(text: &str, snippets: &[TextSnippet]) -> String {
    replace_phrases(
        text,
        snippets
            .iter()
            .map(|snippet| (snippet.say.clone(), snippet.insert.clone())),
        false,
    )
}

pub fn apply_dictionary(text: &str, dictionary: &[TextRule]) -> String {
    replace_phrases(
        text,
        dictionary
            .iter()
            .map(|rule| (rule.from.clone(), rule.to.clone())),
        true,
    )
}

/// Normalizes line breaks and repeated spaces at the end of the
/// deterministic stage.
pub fn normalize_whitespace(text: &str, newlines: NewlineMode) -> String {
    let mut text = match newlines {
        NewlineMode::Preserve => {
            let re = Regex::new(r"[ \t]*\n[ \t]*").expect("valid newline regex");
            re.replace_all(text, "\n").into_owned()
        }
        NewlineMode::Space => text.replace('\n', " "),
    };
    let spaces = Regex::new(r"[ \t]{2,}").expect("valid space regex");
    text = spaces.replace_all(&text, " ").into_owned();
    text.trim().to_string()
}

/// Adds the configured trailing space to a non-empty transcript.
pub fn add_trailing_space(text: &str) -> String {
    if text.is_empty() || text.chars().last().is_some_and(char::is_whitespace) {
        text.to_string()
    } else {
        format!("{text} ")
    }
}

/// Applies the parts of the rules that happen before replacements.
pub fn apply_speech_rules(transcript: &str, rules: &TextRules) -> (String, bool) {
    if !rules.enabled {
        return (transcript.to_string(), false);
    }
    let text = if rules.commands {
        if says_scratch_that(transcript) {
            return (String::new(), true);
        }
        apply_all_caps(transcript)
    } else {
        transcript.to_string()
    };
    let text = apply_snippets(&text, &rules.snippets);
    let text = apply_dictionary(&text, &rules.dictionary);
    (text, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_settings::{NewlineMode, TextRule, TextRules, TextSnippet};

    fn rules() -> TextRules {
        TextRules {
            enabled: true,
            commands: true,
            fillers: true,
            trailing_space: true,
            newlines: NewlineMode::Preserve,
            dictionary: vec![
                TextRule {
                    from: "nix os".into(),
                    to: "NixOS".into(),
                },
                TextRule {
                    from: "acme".into(),
                    to: "Acme Corp".into(),
                },
            ],
            snippets: vec![
                TextSnippet {
                    say: "my mail".into(),
                    insert: "mei@example.com".into(),
                },
                TextSnippet {
                    say: "my mail address".into(),
                    insert: "mei@real.example".into(),
                },
                TextSnippet {
                    say: "loop".into(),
                    insert: "loop".into(),
                },
            ],
        }
    }

    #[test]
    fn dictionary_is_whole_word_and_case_preserving() {
        let rules = rules();
        let (text, discarded) =
            apply_speech_rules("I use nix os and acme. Acme is great. acmex", &rules);
        assert!(!discarded);
        assert_eq!(text, "I use NixOS and Acme Corp. Acme Corp is great. acmex");
    }

    #[test]
    fn snippets_match_longest_and_do_not_rescan_expansions() {
        let rules = rules();
        let (text, _) = apply_speech_rules("my mail address and my mail", &rules);
        assert_eq!(text, "mei@real.example and mei@example.com");
        let (loop_text, _) = apply_speech_rules("say loop", &rules);
        assert_eq!(loop_text, "say loop");
    }

    #[test]
    fn spoken_commands_scratch_that_and_all_caps() {
        let rules = rules();
        assert!(apply_speech_rules("hello scratch that", &rules).1);
        let (text, _) = apply_speech_rules("hello all caps", &rules);
        assert_eq!(text, "HELLO ");
    }

    #[test]
    fn whitespace_and_trailing_space() {
        assert_eq!(
            normalize_whitespace("  a  \n  b  ", NewlineMode::Preserve),
            "a\nb"
        );
        assert_eq!(normalize_whitespace("a\nb", NewlineMode::Space), "a b");
        assert_eq!(add_trailing_space("hello"), "hello ");
        assert_eq!(add_trailing_space("hello "), "hello ");
        assert_eq!(add_trailing_space(""), "");
    }
}
