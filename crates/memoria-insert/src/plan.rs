//! Pure insertion planning: no I/O, fully unit-tested.

use memoria_core::config::{
    InsertionConfig, InsertionMethod, NewlineMode, NonAsciiMode, UnknownFocus,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKind {
    Other,
    Terminal,
    Chromium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Type,
    Paste,
    /// Copy only. Used for terminals in automatic mode: on niri, wtype's
    /// synthetic keyboard events are delivered to GTK apps but ignored by
    /// ghostty/kitty/alacritty, so attempting a paste would lose the text.
    Copy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chord {
    CtrlV,
    CtrlShiftV,
}

impl Chord {
    pub fn wtype_args(self) -> &'static [&'static str] {
        match self {
            Chord::CtrlV => &["-M", "ctrl", "-k", "v", "-m", "ctrl"],
            Chord::CtrlShiftV => &[
                "-M", "ctrl", "-M", "shift", "-k", "v", "-m", "shift", "-m", "ctrl",
            ],
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Chord::CtrlV => "ctrl-v",
            Chord::CtrlShiftV => "ctrl-shift-v",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertionPlan {
    pub method: Method,
    pub chord: Option<Chord>,
    pub app_kind: AppKind,
    pub reason: String,
}

impl InsertionPlan {
    pub fn method_name(&self) -> &'static str {
        match self.method {
            Method::Type => "type",
            Method::Paste => "paste",
            Method::Copy => "copy",
        }
    }
}

const CHROMIUM_IDS: &[&str] = &[
    "chromium",
    "chrome",
    "google-chrome",
    "brave",
    "vivaldi",
    "microsoft-edge",
    "electron",
    "code",
    "vscodium",
    "code-oss",
    "code-insiders",
    "vscode",
    "codium",
    "discord",
    "vesktop",
    "slack",
    "obsidian",
    "notion",
    "spotify",
    "element",
    "signal",
    "teams",
    "zoom",
    "figma",
    "ferdium",
    "zen",
    "zen-beta",
    "helium",
];

const TERMINAL_IDS: &[&str] = &[
    "ghostty",
    "kitty",
    "foot",
    "alacritty",
    "wezterm",
    "konsole",
    "gnome-terminal",
    "xterm",
    "tilix",
    "st",
    "urxvt",
    "rio",
    "contour",
    "warp",
];

fn app_matches(app: &str, tokens: &std::collections::HashSet<&str>, fragments: &[&str]) -> bool {
    for f in fragments {
        if app == *f {
            return true;
        }
        let f_tokens: Vec<&str> = f
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty())
            .collect();
        if !f_tokens.is_empty() && f_tokens.iter().all(|t| tokens.contains(t)) {
            return true;
        }
        let bytes = app.as_bytes();
        let fb = f.as_bytes();
        let mut start = 0;
        while let Some(pos) = app[start..].find(f) {
            let i = start + pos;
            let before_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let after = i + fb.len();
            let after_ok = after >= bytes.len() || !bytes[after].is_ascii_alphanumeric();
            if before_ok && after_ok {
                return true;
            }
            start = i + 1;
            if start >= app.len() {
                break;
            }
        }
    }
    false
}

/// Classify an app id. `pid` enables a `/proc/<pid>/maps` check for Electron/CEF
/// on Linux when the id is not in the list.
pub fn classify_app(app_id: &str, pid: Option<u32>) -> AppKind {
    let app = app_id.to_ascii_lowercase();
    if app.is_empty() {
        return AppKind::Other;
    }
    let tokens: std::collections::HashSet<&str> = app
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    if app_matches(&app, &tokens, TERMINAL_IDS) {
        return AppKind::Terminal;
    }
    if app_matches(&app, &tokens, CHROMIUM_IDS) {
        return AppKind::Chromium;
    }
    if let Some(pid) = pid
        && detect_electron_pid(pid)
    {
        return AppKind::Chromium;
    }
    AppKind::Other
}

pub fn detect_electron_pid(pid: u32) -> bool {
    let Ok(maps) = std::fs::read_to_string(format!("/proc/{pid}/maps")) else {
        return false;
    };
    for (i, line) in maps.lines().enumerate() {
        if i > 6000 {
            break;
        }
        let low = line.to_ascii_lowercase();
        if low.contains("libcef") || low.contains("/electron") || low.contains("chrome-sandbox") {
            return true;
        }
    }
    false
}

pub fn plan_insertion(cfg: &InsertionConfig, text: &str, focus_available: bool) -> InsertionPlan {
    let has_newline = text.contains('\n');
    let has_non_ascii = !text.is_ascii();

    // Per-app override wins over `method`.
    if let Some(app_id) = current_app_id()
        && let Some(m) = cfg.per_app.get(&app_id)
    {
        let (_, pid) = current_app_and_pid();
        let kind = classify_app(&app_id, pid);
        return plan_for_method(*m, kind, cfg, has_newline, has_non_ascii);
    }
    if cfg.method != InsertionMethod::Auto {
        return plan_for_method(cfg.method, AppKind::Other, cfg, has_newline, has_non_ascii);
    }
    if !focus_available {
        return match cfg.unknown_focus {
            UnknownFocus::Paste => InsertionPlan {
                method: Method::Paste,
                chord: Some(Chord::CtrlV),
                app_kind: AppKind::Other,
                reason: "focus could not be determined; pasting instead of typing".into(),
            },
            UnknownFocus::Type => InsertionPlan {
                method: Method::Type,
                chord: None,
                app_kind: AppKind::Other,
                reason: "focus could not be determined; typing (unknown_focus=type)".into(),
            },
        };
    }
    let (app_id, pid) = current_app_and_pid();
    let kind = classify_app(&app_id, pid);
    if has_newline && cfg.newlines == NewlineMode::Preserve {
        let chord = match kind {
            AppKind::Terminal => Chord::CtrlShiftV,
            _ => Chord::CtrlV,
        };
        return InsertionPlan {
            method: Method::Paste,
            chord: Some(chord),
            app_kind: kind,
            reason: "transcript contains newlines; paste preserves them".into(),
        };
    }
    if has_non_ascii && cfg.non_ascii == NonAsciiMode::Paste && cfg!(target_os = "linux") {
        return InsertionPlan {
            method: Method::Paste,
            chord: Some(if kind == AppKind::Terminal {
                Chord::CtrlShiftV
            } else {
                Chord::CtrlV
            }),
            app_kind: kind,
            reason: "transcript contains non-ASCII text; paste on Wayland".into(),
        };
    }
    match kind {
        AppKind::Terminal if cfg!(target_os = "linux") => InsertionPlan {
            method: Method::Copy,
            chord: None,
            app_kind: kind,
            reason: "terminal app: copied to clipboard (synthetic keyboard events are ignored by terminals here)".into(),
        },
        AppKind::Terminal => InsertionPlan {
            method: Method::Type,
            chord: None,
            app_kind: kind,
            reason: "terminal app: direct typing with CGEvent".into(),
        },
        AppKind::Chromium => InsertionPlan {
            method: Method::Paste,
            chord: Some(Chord::CtrlV),
            app_kind: kind,
            reason: "Chromium/Electron app: paste (direct typing corrupts input)".into(),
        },
        AppKind::Other => InsertionPlan {
            method: Method::Type,
            chord: None,
            app_kind: kind,
            reason: "direct typing".into(),
        },
    }
}

fn plan_for_method(
    method: InsertionMethod,
    kind: AppKind,
    _cfg: &InsertionConfig,
    has_newline: bool,
    has_non_ascii: bool,
) -> InsertionPlan {
    match method {
        InsertionMethod::Type => InsertionPlan {
            method: Method::Type,
            chord: None,
            app_kind: kind,
            reason: "method=type".into(),
        },
        InsertionMethod::Paste => InsertionPlan {
            method: Method::Paste,
            chord: Some(if kind == AppKind::Terminal {
                Chord::CtrlShiftV
            } else {
                Chord::CtrlV
            }),
            app_kind: kind,
            reason: if has_newline {
                "method=paste (newlines preserved)".into()
            } else if has_non_ascii {
                "method=paste (non-ASCII)".into()
            } else {
                "method=paste".into()
            },
        },
        InsertionMethod::Auto => InsertionPlan {
            method: if has_newline || has_non_ascii {
                Method::Paste
            } else {
                Method::Type
            },
            chord: if has_newline || has_non_ascii {
                Some(Chord::CtrlV)
            } else {
                None
            },
            app_kind: kind,
            reason: "auto".into(),
        },
    }
}

// The planner needs the current app id to honour per-app overrides. Rather
// than threading it through every call site, the insert crate stores the last
// probed focus in a thread-local (set by `inject_text` / `focused_window`).
std::thread_local! {
    static CURRENT_APP: std::cell::RefCell<(String, Option<u32>)> = const { std::cell::RefCell::new((String::new(), None)) };
}

pub(crate) fn set_current_app(app_id: &str, pid: Option<u32>) {
    CURRENT_APP.with(|c| *c.borrow_mut() = (app_id.to_string(), pid));
}

fn current_app_id() -> Option<String> {
    CURRENT_APP.with(|c| {
        let v = c.borrow();
        if v.0.is_empty() {
            None
        } else {
            Some(v.0.clone())
        }
    })
}

fn current_app_and_pid() -> (String, Option<u32>) {
    CURRENT_APP.with(|c| c.borrow().clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use memoria_core::config::InsertionConfig;

    fn cfg() -> InsertionConfig {
        InsertionConfig::default()
    }

    #[test]
    fn classification_boundaries() {
        assert_eq!(classify_app("steam_app_1627720", None), AppKind::Other);
        assert_eq!(classify_app("zen-beta", None), AppKind::Chromium);
        assert_eq!(classify_app("zen", None), AppKind::Chromium);
        assert_eq!(classify_app("vesktop", None), AppKind::Chromium);
        assert_eq!(classify_app("helium", None), AppKind::Chromium);
        assert_eq!(classify_app("code", None), AppKind::Chromium);
        assert_eq!(
            classify_app("com.mitchellh.ghostty", None),
            AppKind::Terminal
        );
        assert_eq!(classify_app("org.gnome.Terminal", None), AppKind::Terminal);
        assert_eq!(classify_app("st", None), AppKind::Terminal);
        assert_eq!(classify_app("systemsettings", None), AppKind::Other);
        assert_eq!(classify_app("libreoffice-calc", None), AppKind::Other);
        assert_eq!(classify_app("", None), AppKind::Other);
    }

    #[test]
    fn auto_plans() {
        set_current_app("code", Some(0));
        let p = plan_insertion(&cfg(), "hello", true);
        assert_eq!(p.method, Method::Paste);
        assert_eq!(p.chord, Some(Chord::CtrlV));

        set_current_app("wev", None);
        let p = plan_insertion(&cfg(), "hello", true);
        assert_eq!(p.method, Method::Type);

        // newline forces paste
        let p = plan_insertion(&cfg(), "one\ntwo", true);
        assert_eq!(p.method, Method::Paste);

        // non-ASCII forces paste on Linux
        let p = plan_insertion(&cfg(), "héllo", true);
        assert_eq!(p.method, Method::Paste);

        // On Linux, terminals are clipboard-only in automatic mode (wtype is
        // ignored by ghostty/kitty/alacritty); on macOS CGEvent typing works.
        set_current_app("com.mitchellh.ghostty", None);
        let p = plan_insertion(&cfg(), "hello", true);
        if cfg!(target_os = "linux") {
            assert_eq!(p.method, Method::Copy);
            assert!(p.chord.is_none());
        } else {
            assert_eq!(p.method, Method::Type);
        }

        // unknown focus: default paste
        let p = plan_insertion(&cfg(), "hello", false);
        assert_eq!(p.method, Method::Paste);
        assert!(p.reason.contains("could not be determined"));
    }

    #[test]
    fn explicit_method_and_per_app_override() {
        set_current_app("zen", None);
        let mut c = cfg();
        c.method = InsertionMethod::Type;
        assert_eq!(plan_insertion(&c, "hello", true).method, Method::Type);
        c.per_app.insert("zen".into(), InsertionMethod::Paste);
        assert_eq!(plan_insertion(&c, "hello", true).method, Method::Paste);
        c.per_app.insert("zen".into(), InsertionMethod::Type);
        assert_eq!(plan_insertion(&c, "hello", true).method, Method::Type);
        // explicit paste on a terminal still attempts Ctrl+Shift+V
        let mut t = cfg();
        t.per_app
            .insert("com.mitchellh.ghostty".into(), InsertionMethod::Paste);
        set_current_app("com.mitchellh.ghostty", None);
        assert_eq!(
            plan_insertion(&t, "hello", true).chord,
            Some(Chord::CtrlShiftV)
        );
    }

    #[test]
    fn focus_guard_needs_same_window() {
        use memoria_core::state::WindowRef;
        let a = WindowRef {
            app_id: Some("zen".into()),
            window_id: Some(1),
            ..Default::default()
        };
        let b = WindowRef {
            app_id: Some("zen".into()),
            window_id: Some(2),
            ..Default::default()
        };
        assert!(a.same_window(&a));
        assert!(!a.same_window(&b));
    }
}
