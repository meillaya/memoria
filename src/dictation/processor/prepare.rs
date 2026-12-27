//! Speech preparation shared by every dictation: spoken formatting, symbols,
//! the optional deterministic rules, fillers, and the transcript's language.

use super::{DictationStyle, Processed, Source};

/// The speech-only Labs steps, read once per processing run.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct DictationLabs {
    pub(super) spoken_formatting: bool,
    pub(super) spoken_symbols: bool,
    pub(super) filler_words: bool,
    /// Labs › Clean up Italian: hesitations leave Italian dictations and
    /// accent and apostrophe slips are respelled.
    pub(super) italian_cleanup: bool,
    /// Clean up what I say: the on-device tagger removes disfluencies and
    /// formats spoken numbers, emails, and links in English dictations.
    pub(super) clean_up_what_i_say: bool,
    /// Labs › Dictation style's choice while on; None leaves the text as
    /// the corrections and rewrite wrote it.
    pub(super) dictation_style: Option<DictationStyle>,
    /// Labs › Paste short dictations fast: a mode's word cutoff
    /// applies.
    pub(super) skip_short_rewrites: bool,
    /// Labs › Tech terms: spoken letters and listed tech words take their
    /// standard spelling in English dictations.
    pub(super) tech_words: bool,
}

impl DictationLabs {
    /// The switches as this process holds them now.
    pub(super) fn current() -> Self {
        Self {
            spoken_formatting: crate::labs::spoken_formatting(),
            spoken_symbols: crate::labs::spoken_symbols(),
            filler_words: crate::labs::filler_words(),
            italian_cleanup: crate::labs::italian_cleanup(),
            clean_up_what_i_say: crate::app_settings::clean_up_what_i_say(),
            dictation_style: crate::labs::dictation_style(),
            skip_short_rewrites: crate::labs::skip_short_rewrites(),
            tech_words: crate::labs::tech_words(),
        }
    }
}

pub(super) fn prepare_transcript(
    transcript: &str,
    language: &str,
    source: Source,
    labs: DictationLabs,
) -> String {
    prepare_transcript_with_rules(transcript, language, source, labs, None).0
}

pub(super) fn prepare_transcript_with_rules(
    transcript: &str,
    language: &str,
    source: Source,
    labs: DictationLabs,
    rules: Option<&crate::app_settings::TextRules>,
) -> (String, bool) {
    if source != Source::Dictation {
        return (transcript.to_owned(), false);
    }
    if let Some(rules) = rules.filter(|rules| rules.enabled) {
        if rules.commands && crate::dictation::rules::says_scratch_that(transcript) {
            return (String::new(), true);
        }
        let mut text = transcript.to_owned();
        if rules.commands || labs.spoken_formatting {
            text = crate::dictation::spoken_formatting::apply(&text, language);
        } else if labs.clean_up_what_i_say
            && crate::dictation::cleanup::applies_to(language)
            && labs.dictation_style != Some(DictationStyle::Verbatim)
        {
            text = crate::dictation::spoken_formatting::apply_paired_quotes(&text);
        }
        if rules.commands {
            text = crate::dictation::rules::apply_all_caps(&text);
        }
        if labs.spoken_symbols {
            text = crate::dictation::spoken_symbols::apply(&text, language);
        }
        text = crate::dictation::rules::apply_snippets(&text, &rules.snippets);
        text = crate::dictation::rules::apply_dictionary(&text, &rules.dictionary);
        let fillers = labs.filler_words || rules.fillers;
        let unfilled =
            crate::dictation::filler_words::strip_if(&text, language, fillers).unwrap_or(text);
        let unfilled =
            crate::dictation::repeats::strip_if(&unfilled, language, fillers).unwrap_or(unfilled);
        let text = crate::dictation::italian_cleanup::apply_if(
            &unfilled,
            language,
            labs.italian_cleanup,
            labs.dictation_style == Some(DictationStyle::Verbatim),
        )
        .unwrap_or(unfilled);
        return (
            crate::dictation::rules::normalize_whitespace(&text, rules.newlines),
            false,
        );
    }
    let formatted;
    let transcript = if labs.spoken_formatting {
        formatted = crate::dictation::spoken_formatting::apply(transcript, language);
        formatted.as_str()
    } else if labs.clean_up_what_i_say
        && crate::dictation::cleanup::applies_to(language)
        && labs.dictation_style != Some(DictationStyle::Verbatim)
    {
        formatted = crate::dictation::spoken_formatting::apply_paired_quotes(transcript);
        formatted.as_str()
    } else {
        transcript
    };
    let symbolized;
    let transcript = if labs.spoken_symbols {
        symbolized = crate::dictation::spoken_symbols::apply(transcript, language);
        symbolized.as_str()
    } else {
        transcript
    };
    // Only English dictations drop English fillers: "er" and "um" are
    // ordinary words in other languages, and "auto" says nothing about the
    // language. Russian, French, and "auto" ones drop Russian and French
    // hesitations instead ("heu" only in French: it is German for hay).
    let unfilled =
        crate::dictation::filler_words::strip_if(transcript, language, labs.filler_words)
            .unwrap_or_else(|| transcript.to_owned());
    // The same switch drops stuttered and pause-repeated function words in
    // French and English, after the fillers so "de euh de" closes up too.
    let unfilled = crate::dictation::repeats::strip_if(&unfilled, language, labs.filler_words)
        .unwrap_or(unfilled);
    let cleaned = crate::dictation::italian_cleanup::apply_if(
        &unfilled,
        language,
        labs.italian_cleanup,
        labs.dictation_style == Some(DictationStyle::Verbatim),
    )
    .unwrap_or(unfilled);
    (cleaned, false)
}

pub(super) fn with_style(
    mut processed: Processed,
    style: Option<DictationStyle>,
    is_dictation: bool,
    language: &str,
    tech_terms: Option<&[String]>,
    trailing_space: bool,
) -> Processed {
    processed.text =
        crate::dictation::style::format_dictation(&processed.text, style, is_dictation, language);
    // Verbatim keeps the model's words exactly as heard.
    if let Some(terms) = tech_terms
        && style != Some(DictationStyle::Verbatim)
    {
        processed.text =
            crate::dictation::tech_words::apply_if(&processed.text, language, true, terms);
    }
    if is_dictation && trailing_space {
        processed.text = crate::dictation::rules::add_trailing_space(&processed.text);
    }
    processed
}
