//! Pure Linux insertion decisions: focus guard, terminal copy-only and
//! per-application methods. The paste path supplies the observations.

use crate::app_settings::{InsertionMethod, InsertionSettings};
use crate::linux::context::{FocusedApp, same_focus};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CopyReason {
    Terminal,
    FocusChanged,
    AppMethod,
    TypeUnavailable,
}

impl CopyReason {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Terminal => "Copied to clipboard — terminal",
            Self::FocusChanged => "Copied — window changed",
            Self::AppMethod => "Copied to clipboard",
            Self::TypeUnavailable => "Typing isn't available here; copied",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Decision {
    Paste { shift: bool },
    Type,
    Copy(CopyReason),
}

/// Decide how a finished dictation that would paste is inserted. Returns
/// `None` when the policy is off or leaves the ordinary paste unchanged.
pub(crate) fn resolve(
    settings: &InsertionSettings,
    start: Option<&FocusedApp>,
    current: Option<&FocusedApp>,
    explicit_terminal_paste: bool,
) -> Option<Decision> {
    if !settings.enabled {
        return None;
    }
    if settings.focus_guard
        && let Some(start) = start
    {
        match current {
            Some(current) if same_focus(start, current) => {}
            _ => return Some(Decision::Copy(CopyReason::FocusChanged)),
        }
    }
    let method = current.map_or(InsertionMethod::Auto, |focus| method_for(settings, focus));
    let terminal = current.is_some_and(is_terminal);
    match method {
        InsertionMethod::Copy => Some(Decision::Copy(CopyReason::AppMethod)),
        InsertionMethod::Type => Some(Decision::Type),
        InsertionMethod::Paste => Some(Decision::Paste {
            shift: terminal || explicit_terminal_paste,
        }),
        InsertionMethod::Auto => {
            if explicit_terminal_paste {
                return Some(Decision::Paste { shift: true });
            }
            if terminal {
                return if settings.terminal_copy_only {
                    Some(Decision::Copy(CopyReason::Terminal))
                } else {
                    Some(Decision::Paste { shift: true })
                };
            }
            None
        }
    }
}

fn method_for(settings: &InsertionSettings, focus: &FocusedApp) -> InsertionMethod {
    let mut candidates = Vec::new();
    for value in [focus.app_id.as_deref(), focus.application.as_deref()]
        .into_iter()
        .flatten()
    {
        let lower = value.to_ascii_lowercase();
        candidates.push(lower.clone());
        if let Some(leaf) = lower.rsplit('.').next()
            && leaf != lower
        {
            candidates.push(leaf.to_string());
        }
    }
    for candidate in candidates {
        if let Some((_, method)) = settings
            .methods
            .iter()
            .find(|(key, _)| key.trim().eq_ignore_ascii_case(&candidate))
        {
            return *method;
        }
    }
    InsertionMethod::Auto
}

const TERMINALS: &[&str] = &[
    "ghostty",
    "com.mitchellh.ghostty",
    "kitty",
    "alacritty",
    "wezterm",
    "wezterm-gui",
    "org.wezfurlong.wezterm",
    "foot",
    "footclient",
    "gnome-terminal",
    "gnome-terminal-server",
    "org.gnome.terminal",
    "org.gnome.console",
    "kgx",
    "konsole",
    "org.kde.konsole",
    "tilix",
    "com.gexperts.tilix",
    "com.raggesilver.blackbox",
    "blackbox",
    "dev.warp.warp",
    "rio",
    "contour",
    "xterm",
    "uxterm",
    "urxvt",
    "rxvt",
    "st",
    "st-256color",
    "terminator",
    "qterminal",
    "lxterminal",
    "xfce4-terminal",
    "sakura",
    "ptyxis",
    "org.gnome.ptyxis",
    "tabby",
    "hyper",
    "extraterm",
    "cool-retro-term",
];

pub(crate) fn is_terminal(focus: &FocusedApp) -> bool {
    [focus.app_id.as_deref(), focus.application.as_deref()]
        .into_iter()
        .flatten()
        .any(|value| {
            let lower = value.to_ascii_lowercase();
            let leaf = lower.rsplit('.').next().unwrap_or(lower.as_str());
            TERMINALS.contains(&lower.as_str()) || TERMINALS.contains(&leaf)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_settings::{InsertionMethod, InsertionSettings};
    use std::collections::BTreeMap;

    fn focus(app_id: &str, application: &str) -> FocusedApp {
        FocusedApp {
            app_id: Some(app_id.into()),
            application: Some(application.into()),
            ..Default::default()
        }
    }

    fn enabled() -> InsertionSettings {
        InsertionSettings {
            enabled: true,
            ..Default::default()
        }
    }

    #[test]
    fn terminals_are_recognized_by_id_and_class() {
        assert!(is_terminal(&focus("com.mitchellh.ghostty", "ghostty")));
        assert!(is_terminal(&focus("kitty", "kitty")));
        assert!(is_terminal(&focus("Alacritty", "ghostty")));
        assert!(!is_terminal(&focus("dev.zed.Zed", "Zed")));
    }

    #[test]
    fn terminal_auto_copies_unless_the_terminal_shortcut_asked_to_paste() {
        let settings = enabled();
        let terminal = focus("com.mitchellh.ghostty", "ghostty");
        assert_eq!(
            resolve(&settings, None, Some(&terminal), false),
            Some(Decision::Copy(CopyReason::Terminal))
        );
        assert_eq!(
            resolve(&settings, None, Some(&terminal), true),
            Some(Decision::Paste { shift: true })
        );
        assert_eq!(
            resolve(&settings, None, Some(&focus("Zed", "Zed")), false),
            None
        );
    }

    #[test]
    fn focus_change_copies_before_methods_and_terminal_rules() {
        let settings = enabled();
        let start = focus("kitty", "kitty");
        let current = focus("kitty", "kitty");
        assert_eq!(
            resolve(&settings, Some(&start), Some(&current), false),
            Some(Decision::Copy(CopyReason::Terminal))
        );
        let other = focus("dev.zed.Zed", "Zed");
        assert_eq!(
            resolve(&settings, Some(&start), Some(&other), false),
            Some(Decision::Copy(CopyReason::FocusChanged))
        );
        assert_eq!(
            resolve(&settings, Some(&start), None, false),
            Some(Decision::Copy(CopyReason::FocusChanged))
        );
    }

    #[test]
    fn per_app_methods_win_and_case_is_ignored() {
        let mut settings = enabled();
        settings.terminal_copy_only = false;
        settings.methods = BTreeMap::from([
            ("ghostty".into(), InsertionMethod::Type),
            ("zed".into(), InsertionMethod::Paste),
            ("slack".into(), InsertionMethod::Copy),
        ]);
        let terminal = focus("com.mitchellh.ghostty", "ghostty");
        assert_eq!(
            resolve(&settings, None, Some(&terminal), false),
            Some(Decision::Type)
        );
        assert_eq!(
            resolve(&settings, None, Some(&focus("Zed", "Zed")), false),
            Some(Decision::Paste { shift: false })
        );
        assert_eq!(
            resolve(&settings, None, Some(&focus("Slack", "Slack")), false),
            Some(Decision::Copy(CopyReason::AppMethod))
        );
    }

    #[test]
    fn disabled_policy_does_nothing() {
        let settings = InsertionSettings::default();
        let terminal = focus("kitty", "kitty");
        assert_eq!(resolve(&settings, None, Some(&terminal), false), None);
    }
}
