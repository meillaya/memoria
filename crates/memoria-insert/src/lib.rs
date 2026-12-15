//! Insertion planning and execution. Pure planning is always compiled; the
//! OS-specific backends are behind `cfg(target_os)`.
//!
//! Linux (Wayland/niri): `wtype` for synthetic keys, `wl-clipboard` for the
//! clipboard. Native virtual-keyboard support can replace `wtype` later
//! without touching the planner. macOS: CGEvent + NSPasteboard (macos.rs).
#![forbid(unsafe_code)]

pub mod plan;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "linux")]
mod native_wayland;
#[cfg(target_os = "linux")]
mod virtual_keyboard;

use memoria_core::config::InsertionConfig;
use memoria_core::state::WindowRef;

pub use plan::{AppKind, Chord, InsertionPlan, Method, classify_app, plan_insertion};

/// A snapshot of the focused window. `available == false` means the probe
/// failed or the compositor has no window (e.g. lock screen).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FocusInfo {
    pub available: bool,
    pub window: WindowRef,
    pub error: Option<String>,
}

impl FocusInfo {
    pub fn available(window: WindowRef) -> Self {
        Self {
            available: true,
            window,
            error: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InjectOutcome {
    pub ok: bool,
    /// "typed" | "pasted" | "copied" | "none"
    pub mode: String,
    pub method: String,
    pub chars: usize,
    pub inject_ms: u64,
    pub detail: String,
    pub guard_triggered: bool,
    pub start_window: Option<WindowRef>,
    pub current_window: Option<WindowRef>,
}

/// Inspect the focused window (Linux: niri IPC; macOS: NSWorkspace).
pub fn focused_window() -> FocusInfo {
    #[cfg(target_os = "linux")]
    {
        linux::focused_window()
    }
    #[cfg(target_os = "macos")]
    {
        macos::focused_window()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        FocusInfo {
            available: false,
            window: WindowRef::default(),
            error: Some("unsupported platform".into()),
        }
    }
}

/// Inject `text` according to config, applying the focus guard.
///
/// `start_focus` is the focused window captured when recording started (None
/// for manual `transcribe` invocations, which cannot be guarded).
pub fn inject_text(
    text: &str,
    cfg: &InsertionConfig,
    start_focus: Option<&WindowRef>,
) -> InjectOutcome {
    let t0 = std::time::Instant::now();
    let chars = text.chars().count();
    let mut outcome = InjectOutcome {
        ok: false,
        mode: "none".into(),
        method: "none".into(),
        chars,
        inject_ms: 0,
        detail: String::new(),
        guard_triggered: false,
        start_window: start_focus.cloned(),
        current_window: None,
    };
    if text.trim().is_empty() {
        outcome.ok = true;
        outcome.detail = "empty transcript, nothing to inject".into();
        return outcome;
    }
    let current = focused_window();
    outcome.current_window = Some(current.window.clone());

    // Focus guard: never type/paste into a window different from the one that
    // was focused when recording started. Clipboard is the safe landing spot.
    if cfg.focus_guard
        && let Some(start) = start_focus
    {
        let changed = !current.available || !start.same_window(&current.window);
        if changed {
            let copied = sys_clipboard_set(text);
            outcome.ok = copied.is_ok();
            outcome.mode = if copied.is_ok() {
                "copied".into()
            } else {
                "none".into()
            };
            outcome.method = "clipboard".into();
            outcome.guard_triggered = true;
            outcome.detail = match copied {
                    Ok(()) => "focus changed since recording started; text copied to the clipboard instead of injecting into the new window".into(),
                    Err(e) => format!("focus changed and clipboard fallback failed: {e}"),
                };
            outcome.inject_ms = t0.elapsed().as_millis() as u64;
            return outcome;
        }
    }

    plan::set_current_app(
        current.window.app_id.as_deref().unwrap_or(""),
        current.window.pid,
    );
    let plan = plan_insertion(cfg, text, current.available);
    outcome.method = plan.method_name().into();
    let exec = execute(text, cfg, &plan);
    outcome.inject_ms = t0.elapsed().as_millis() as u64;
    match exec {
        Ok((mode, detail)) => {
            outcome.ok = true;
            outcome.mode = mode;
            outcome.detail = detail;
        }
        Err(e) => {
            outcome.ok = false;
            outcome.mode = "none".into();
            outcome.detail = e;
        }
    }
    outcome
}

pub(crate) fn sys_clipboard_set(text: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        linux::clipboard_set(text)
    }
    #[cfg(target_os = "macos")]
    {
        macos::clipboard_set(text)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = text;
        Err("unsupported platform".into())
    }
}

fn execute(
    text: &str,
    cfg: &InsertionConfig,
    plan: &InsertionPlan,
) -> Result<(String, String), String> {
    if plan.method == plan::Method::Copy {
        sys_clipboard_set(text)?;
        return Ok((
            "copied".into(),
            "terminal app: text copied to clipboard; synthetic keys are ignored by terminals on this compositor".into(),
        ));
    }
    #[cfg(target_os = "linux")]
    {
        linux::execute(text, cfg, plan)
    }
    #[cfg(target_os = "macos")]
    {
        macos::execute(text, cfg, plan)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (text, cfg, plan);
        Err("unsupported platform".into())
    }
}

/// Copy text to the clipboard only (used by `copy-last` and tests).
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    sys_clipboard_set(text)
}
