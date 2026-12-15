//! Menu-bar / system-tray item. Linux uses StatusNotifierItem over D-Bus; a
//! tray host is optional — without one the app still works via the compositor
//! keybinding and `memoria settings`.

use memoria_core::ipc::{Request, StartOverrides};
use memoria_engine::EngineHandle;
use rune::{AppHandle, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

use crate::copy as c;
use crate::state::{AppState, Page};

fn mic_icon() -> TrayIcon {
    const N: u32 = 44;
    let c = (N as f32 - 1.0) / 2.0;
    let mut pixels = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let dx = x as f32 - c;
            let dy = y as f32 - c;
            // capsule
            let cap_x = dx.abs();
            let cap_y = (dy + 4.0).abs();
            let cap = if cap_y <= 7.0 {
                1.0
            } else {
                (7.5 - ((cap_y - 7.0).powi(2) + (cap_x - 0.0).powi(2)).sqrt()).clamp(0.0, 1.0)
            };
            // body: narrow rounded rect from y=-11..3
            let body_top = dy + 11.0;
            let body_bot = dy - 3.0;
            let body = if cap_x <= 4.5 && body_top >= 0.0 && body_bot <= 0.0 {
                1.0
            } else if cap_x <= 4.5 {
                let edge = if body_top < 0.0 { -body_top } else { body_bot };
                (1.0 - (edge - 4.0).max(0.0)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            // arc cradle
            let r = (dx * dx + (dy - 2.0).powi(2)).sqrt();
            let arc = (1.4 - (r - 9.5).abs()).clamp(0.0, 1.0) * if dy > 1.0 { 1.0 } else { 0.0 };
            // stem + base
            let stem =
                (1.3 - dx.abs()).clamp(0.0, 1.0) * if dy > 10.0 && dy < 16.0 { 1.0 } else { 0.0 };
            let base =
                (1.3 - (dy - 16.5).abs()).clamp(0.0, 1.0) * if dx.abs() < 6.0 { 1.0 } else { 0.0 };
            let alpha = body.max(arc).max(stem).max(base).max(cap);
            // Keep white pixels for macOS template tinting.
            let idx = ((y * N + x) * 4) as usize;
            pixels[idx..idx + 4].copy_from_slice(&[240, 240, 240, (alpha * 255.0) as u8]);
        }
    }
    let icon = TrayIcon::rgba(N, N, pixels);
    #[cfg(target_os = "macos")]
    {
        // Template images let macOS tint the menu-bar icon for light/dark.
        icon.template(true)
    }
    #[cfg(not(target_os = "macos"))]
    {
        icon
    }
}

fn menu() -> Vec<TrayItem> {
    vec![
        TrayItem::Action {
            id: "start".into(),
            label: c::TRAY_START.into(),
            enabled: true,
        },
        TrayItem::Action {
            id: "stop".into(),
            label: c::TRAY_STOP.into(),
            enabled: true,
        },
        TrayItem::Action {
            id: "cancel".into(),
            label: c::TRAY_CANCEL.into(),
            enabled: true,
        },
        TrayItem::Separator,
        TrayItem::Action {
            id: "copy".into(),
            label: c::TRAY_COPY_LAST.into(),
            enabled: true,
        },
        TrayItem::Action {
            id: "settings".into(),
            label: c::TRAY_SETTINGS.into(),
            enabled: true,
        },
        TrayItem::Action {
            id: "history".into(),
            label: c::TRAY_HISTORY.into(),
            enabled: true,
        },
        TrayItem::Separator,
        TrayItem::Action {
            id: "quit".into(),
            label: c::TRAY_QUIT.into(),
            enabled: true,
        },
    ]
}

fn send_async(engine: &EngineHandle, req: Request) {
    let engine = engine.clone();
    std::thread::spawn(move || {
        let resp = engine.request(req);
        if !resp.ok
            && let Some(e) = resp.error
        {
            tracing::warn!("tray request failed: {e}");
        }
    });
}

pub fn install(engine: EngineHandle, app: AppHandle<AppState>) -> Option<Tray> {
    let spec = TraySpec::new("dev.memoria.app", "Memoria", mic_icon())
        .tooltip("Memoria")
        .menu(menu());
    match Tray::new(spec, move |event| match event {
        TrayEvent::Activate { token } => {
            if let Some(token) = token {
                app.activate(token);
            } else {
                app.open();
            }
        }
        TrayEvent::Menu(id) => match id.as_str() {
            "start" => send_async(
                &engine,
                Request::Start {
                    overrides: StartOverrides::default(),
                },
            ),
            "stop" => send_async(&engine, Request::Stop),
            "cancel" => send_async(&engine, Request::Cancel),
            "copy" => send_async(&engine, Request::CopyLast),
            "settings" => app.open(),
            "history" => {
                app.update(|s, _| {
                    s.page = Page::History;
                    s.status = None;
                    s.refresh_history();
                });
                app.open();
            }
            "quit" => {
                send_async(&engine, Request::Shutdown);
                app.quit();
            }
            _ => {}
        },
        _ => {}
    }) {
        Ok(tray) => Some(tray),
        Err(e) => {
            tracing::warn!("tray unavailable: {e}");
            None
        }
    }
}
