//! macOS insertion: CGEvent Unicode typing, clipboard + Cmd+V paste, app-level
//! focus guard and secure-input/accessibility checks.
//!
//! Typing uses `CGEventKeyboardSetUnicodeString` in 16-UTF-16-unit chunks.
//! The focus guard compares the frontmost application's bundle id captured at
//! recording start with the one at insertion time; a change (or an
//! unavailable probe) copies to the clipboard instead of injecting.

use memoria_core::config::InsertionConfig;
use memoria_core::state::WindowRef;
use memoria_platform::macos;

use crate::{Chord, FocusInfo, InsertionPlan, Method};

pub fn focused_window() -> FocusInfo {
    let trusted = macos::accessibility_trusted();
    match macos::frontmost_app() {
        Some(app) => {
            let window = WindowRef {
                app_id: app.name.clone().or_else(|| app.bundle_id.clone()),
                bundle_id: app.bundle_id.clone(),
                title: None,
                window_id: None,
                pid: Some(app.pid),
            };
            let available = window.is_available();
            let mut error = None;
            if available && !trusted {
                error = Some("Accessibility permission is not granted".into());
            }
            FocusInfo {
                available,
                window,
                error,
            }
        }
        None => FocusInfo {
            available: false,
            window: WindowRef::default(),
            error: Some("no frontmost application".into()),
        },
    }
}

pub fn clipboard_set(text: &str) -> Result<(), String> {
    macos::clipboard_set_text(text)
}

fn paste(text: &str, cfg: &InsertionConfig) -> Result<(String, String), String> {
    let previous = if cfg.restore_clipboard {
        macos::clipboard_get_text()
    } else {
        None
    };
    macos::clipboard_set_text(text)?;
    std::thread::sleep(std::time::Duration::from_millis(40));
    let result = macos::paste_chord();
    std::thread::sleep(std::time::Duration::from_millis(220));
    if cfg.restore_clipboard
        && let Some(prev) = previous
    {
        let _ = macos::clipboard_set_text(&prev);
    }
    match result {
        Ok(()) => Ok(("pasted".into(), "pasted via clipboard + Cmd+V".into())),
        Err(e) => Ok((
            "copied".into(),
            format!("text left on clipboard; paste chord failed: {e}"),
        )),
    }
}

pub fn execute(
    text: &str,
    cfg: &InsertionConfig,
    plan: &InsertionPlan,
) -> Result<(String, String), String> {
    // Without Accessibility permission CGEvent posting is silently dropped by
    // the system. Copy instead of pretending the text was inserted.
    if !macos::accessibility_trusted() && !matches!(plan.method, Method::Copy) {
        clipboard_set(text)?;
        return Ok((
            "copied".into(),
            "Accessibility permission is not granted; text copied to clipboard".into(),
        ));
    }
    if macos::secure_input_enabled() && !matches!(plan.method, Method::Copy) {
        clipboard_set(text)?;
        return Ok((
            "copied".into(),
            "secure input is active; text copied to clipboard".into(),
        ));
    }
    match plan.method {
        Method::Copy => {
            clipboard_set(text)?;
            Ok(("copied".into(), "text copied to clipboard".into()))
        }
        Method::Type => match macos::type_text(text) {
            Ok(()) => Ok((
                "typed".into(),
                format!("typed {} chars with CGEvent", text.chars().count()),
            )),
            Err(e) => paste(text, cfg)
                .map(|(mode, detail)| (mode, format!("typing failed ({e}); {detail}"))),
        },
        Method::Paste => paste(text, cfg),
    }
}

// Keep the planner's chord enum linked for parity with Linux; on macOS the
// paste chord is always Cmd+V.
#[allow(dead_code)]
fn _chord_is_cmd_v(chord: Chord) -> bool {
    matches!(chord, Chord::CtrlV | Chord::CtrlShiftV)
}
