//! Linux/Wayland (niri) insertion: `wtype` for keys and `wl-clipboard` for the
//! clipboard. Both are small, packaged dependencies; the planner stays pure.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

use memoria_core::config::InsertionConfig;
use memoria_core::state::WindowRef;

use crate::native_wayland;
use crate::{Chord, FocusInfo, InsertionPlan, Method};

fn niri_socket() -> Option<String> {
    if let Ok(s) = std::env::var("NIRI_SOCKET")
        && !s.is_empty()
    {
        return Some(s);
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let dir = std::path::PathBuf::from(runtime);
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("niri.") && n.ends_with(".sock"))
        .collect();
    names.sort();
    names
        .first()
        .map(|n| dir.join(n).to_string_lossy().into_owned())
}

pub fn focused_window() -> FocusInfo {
    let mut cmd = Command::new("niri");
    cmd.args(["msg", "--json", "focused-window"]);
    if let Some(sock) = niri_socket() {
        cmd.env("NIRI_SOCKET", sock);
    }
    cmd.stdin(Stdio::null());
    let output = match cmd.output() {
        Ok(o) => o,
        Err(e) => {
            return FocusInfo {
                available: false,
                window: WindowRef::default(),
                error: Some(format!("niri unavailable: {e}")),
            };
        }
    };
    if !output.status.success() {
        return FocusInfo {
            available: false,
            window: WindowRef::default(),
            error: Some(format!(
                "niri msg failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )),
        };
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let text = text.trim();
    if text.is_empty() || text == "null" {
        return FocusInfo {
            available: false,
            window: WindowRef::default(),
            error: Some("no focused window".into()),
        };
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return FocusInfo {
            available: false,
            window: WindowRef::default(),
            error: Some("invalid niri JSON".into()),
        };
    };
    let window = WindowRef {
        app_id: v.get("app_id").and_then(|x| x.as_str()).map(str::to_string),
        bundle_id: None,
        title: v.get("title").and_then(|x| x.as_str()).map(str::to_string),
        window_id: v.get("id").and_then(|x| x.as_u64()),
        pid: v.get("pid").and_then(|x| x.as_u64()).map(|p| p as u32),
    };
    let available = window.is_available();
    FocusInfo {
        available,
        window,
        error: if available {
            None
        } else {
            Some("focused window has no app id".into())
        },
    }
}

pub fn clipboard_set(text: &str) -> Result<(), String> {
    let mut child = Command::new("wl-copy")
        .args(["--type", "text/plain"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("wl-copy unavailable: {e}"))?;
    {
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "wl-copy has no stdin".to_string())?;
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("wl-copy write failed: {e}"))?;
    }
    let status = child
        .wait()
        .map_err(|e| format!("wl-copy wait failed: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("wl-copy exited with {status}"))
    }
}

fn clipboard_get_text() -> Option<String> {
    let output = Command::new("wl-paste")
        .args(["--no-newline", "--type", "text/plain"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

fn wtype(args: &[&str]) -> Result<(), String> {
    let output = Command::new("wtype")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("wtype unavailable: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "wtype failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn paste(text: &str, cfg: &InsertionConfig, chord: Chord) -> Result<(String, String), String> {
    let previous = if cfg.restore_clipboard {
        clipboard_get_text()
    } else {
        None
    };
    clipboard_set(text)?;
    // Give the clipboard daemon a moment to own the selection before pasting.
    std::thread::sleep(Duration::from_millis(30));
    // Prefer the in-process virtual keyboard; fall back to wtype when the
    // compositor lacks the protocol or the connection fails.
    let (result, how) = match native_wayland::paste_chord(matches!(chord, Chord::CtrlShiftV)) {
        Ok(()) => (Ok(()), "native virtual keyboard"),
        Err(native_err) => match wtype(chord.wtype_args()) {
            Ok(()) => (Ok(()), "wtype"),
            Err(e) => (Err(format!("native: {native_err}; wtype: {e}")), "none"),
        },
    };
    std::thread::sleep(Duration::from_millis(140));
    if cfg.restore_clipboard
        && let Some(prev) = previous
    {
        let _ = clipboard_set(&prev);
    }
    match result {
        Ok(()) => Ok((
            "pasted".into(),
            format!("pasted via clipboard + {} {}", how, chord.label()),
        )),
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
    match plan.method {
        Method::Type => match native_wayland::type_text(text) {
            Ok(()) => Ok((
                "typed".into(),
                format!(
                    "typed {} chars with native Wayland virtual keyboard",
                    text.chars().count()
                ),
            )),
            Err(native_err) => {
                let mut args: Vec<&str> = vec!["--"];
                args.push(text);
                match wtype(&args) {
                    Ok(()) => Ok((
                        "typed".into(),
                        format!(
                            "typed {} chars with wtype (native unavailable: {native_err})",
                            text.chars().count()
                        ),
                    )),
                    Err(e) => {
                        // Never lose text: fall back to paste, then clipboard-only.
                        let chord = plan.chord.unwrap_or(Chord::CtrlV);
                        let (mode, detail) = paste(text, cfg, chord)?;
                        Ok((mode, format!("typing failed ({e}); {detail}")))
                    }
                }
            }
        },
        Method::Paste => paste(text, cfg, plan.chord.unwrap_or(Chord::CtrlV)),
        Method::Copy => {
            clipboard_set(text)?;
            Ok(("copied".into(), "text copied to clipboard".into()))
        }
    }
}
