//! macOS OS primitives behind safe wrappers: frontmost app, CGEvent keyboard
//! injection, clipboard, accessibility/secure-input checks. All audited
//! `unsafe` stays in this crate.

use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use objc2_app_kit::NSWorkspace;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> bool;
}

/// Whether this process may post synthetic events (Accessibility permission).
pub fn accessibility_trusted() -> bool {
    // SAFETY: AXIsProcessTrusted takes no arguments and only reads process state.
    unsafe { AXIsProcessTrusted() }
}

/// True while a password field or similar secure input is active; synthetic
/// events are suppressed by the system in that state and must not be attempted.
pub fn secure_input_enabled() -> bool {
    // SAFETY: IsSecureEventInputEnabled takes no arguments and is thread-safe.
    unsafe { IsSecureEventInputEnabled() }
}

#[derive(Debug, Clone)]
pub struct FrontApp {
    pub bundle_id: Option<String>,
    pub name: Option<String>,
    pub pid: u32,
}

/// Frontmost application (bundle id, localized name, pid).
pub fn frontmost_app() -> Option<FrontApp> {
    let workspace = NSWorkspace::sharedWorkspace();
    let app = workspace.frontmostApplication()?;
    let bundle_id = app.bundleIdentifier().map(|s| s.to_string());
    let name = app.localizedName().map(|s| s.to_string());
    let pid = app.processIdentifier();
    Some(FrontApp {
        bundle_id,
        name,
        pid: pid.max(0) as u32,
    })
}

fn source() -> Result<CGEventSource, String> {
    CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|_| "cannot create CGEventSource".to_string())
}

fn event_source_hid() -> Result<CGEventSource, String> {
    source()
}

/// Type arbitrary text with CGEvent Unicode strings, in small chunks.
pub fn type_text(text: &str) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    let source = event_source_hid()?;
    let mut chunk = String::new();
    let mut units = 0usize;
    let flush = |chunk: &mut String, source: &CGEventSource| -> Result<(), String> {
        if chunk.is_empty() {
            return Ok(());
        }
        let down = CGEvent::new_keyboard_event(source.clone(), 0, true)
            .map_err(|_| "keyboard event failed".to_string())?;
        down.set_string(chunk);
        down.post(CGEventTapLocation::HID);
        let up = CGEvent::new_keyboard_event(source.clone(), 0, false)
            .map_err(|_| "keyboard event failed".to_string())?;
        up.post(CGEventTapLocation::HID);
        chunk.clear();
        std::thread::sleep(std::time::Duration::from_millis(1));
        Ok(())
    };
    for ch in text.chars() {
        let len = ch.len_utf16();
        if units + len > 16 && !chunk.is_empty() {
            flush(&mut chunk, &source)?;
            units = 0;
        }
        chunk.push(ch);
        units += len;
    }
    flush(&mut chunk, &source)
}

/// Paste with Cmd+V (virtual keycode 9 = 'v').
pub fn paste_chord() -> Result<(), String> {
    let source = event_source_hid()?;
    let down = CGEvent::new_keyboard_event(source.clone(), 9, true)
        .map_err(|_| "keyboard event failed".to_string())?;
    down.set_flags(CGEventFlags::CGEventFlagCommand);
    down.post(CGEventTapLocation::HID);
    let up = CGEvent::new_keyboard_event(source, 9, false)
        .map_err(|_| "keyboard event failed".to_string())?;
    up.set_flags(CGEventFlags::CGEventFlagCommand);
    up.post(CGEventTapLocation::HID);
    Ok(())
}

pub fn clipboard_get_text() -> Option<String> {
    let mut cb = arboard::Clipboard::new().ok()?;
    cb.get_text().ok()
}

pub fn clipboard_set_text(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("clipboard unavailable: {e}"))?;
    cb.set_text(text.to_string())
        .map_err(|e| format!("clipboard write failed: {e}"))
}

/// Microphone authorization status ("authorized", "denied", "restricted",
/// "not_determined", or "unknown"). Without Info.plist
/// NSMicrophoneUsageDescription the system terminates the app on first access.
pub fn microphone_status() -> &'static str {
    use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
    // SAFETY: AVMediaTypeAudio is a framework constant; the authorization query
    // takes a valid media type and only reads TCC state.
    unsafe {
        let Some(media_type) = AVMediaTypeAudio else {
            return "unknown";
        };
        let status = AVCaptureDevice::authorizationStatusForMediaType(media_type);
        if status == AVAuthorizationStatus::Authorized {
            "authorized"
        } else if status == AVAuthorizationStatus::Denied {
            "denied"
        } else if status == AVAuthorizationStatus::Restricted {
            "restricted"
        } else if status == AVAuthorizationStatus::NotDetermined {
            "not_determined"
        } else {
            "unknown"
        }
    }
}

/// Open the relevant macOS Privacy & Security pane.
pub fn open_privacy_settings(pane: &str) {
    let url = match pane {
        "microphone" => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
        }
        "accessibility" => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
        }
        "input_monitoring" => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent"
        }
        _ => "x-apple.systempreferences:com.apple.preference.security?Privacy",
    };
    let _ = std::process::Command::new("open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}
