//! Background thread that mirrors the engine snapshot into the UI and drives
//! the HUD overlay (show/hide, timer, transient result message).

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use memoria_core::state::Phase;
use memoria_engine::{EngineHandle, Snapshot};
use rune::{AppHandle, OverlayHandle};

use crate::copy as c;
use crate::hud::{HudKind, HudState};
use crate::state::AppState;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn busy(phase: Phase) -> bool {
    matches!(
        phase,
        Phase::Arming
            | Phase::Recording
            | Phase::Stopping
            | Phase::Transcribing
            | Phase::Cleaning
            | Phase::Inserting
    )
}

fn error_label(err: &str) -> String {
    let low = err.to_ascii_lowercase();
    if low.contains("audio")
        || low.contains("microphone")
        || low.contains("pw-record")
        || low.contains("capture source")
    {
        c::HUD_NO_MIC.into()
    } else if low.contains("model") {
        c::HUD_MODEL_MISSING.into()
    } else {
        err.chars().take(48).collect()
    }
}

fn notify(summary: &str, body: &str) {
    let _ = std::process::Command::new("notify-send")
        .args([
            "--app-name",
            "Memoria",
            "--expire-time",
            "2500",
            summary,
            body,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

pub fn spawn(app: AppHandle<AppState>, hud: OverlayHandle<HudState>, engine: EngineHandle) {
    std::thread::spawn(move || {
        let mut last_seen_updated = u64::MAX;
        let mut shown = false;
        let mut last_hud: Option<(HudKind, String, u64, u32)> = None;
        let mut transient: Option<(HudKind, String, Instant)> = None;
        loop {
            let snap: Snapshot = engine.snapshot();
            let now = Instant::now();
            let phase_busy = busy(snap.phase);

            if snap.updated_ms != last_seen_updated {
                let first = last_seen_updated == u64::MAX;
                last_seen_updated = snap.updated_ms;
                if !first && !phase_busy {
                    if let Some(err) = &snap.last_error {
                        transient = Some((
                            HudKind::Error,
                            error_label(err),
                            now + Duration::from_millis(2800),
                        ));
                    } else if let Some(last) = &snap.last {
                        if last.guard_triggered {
                            notify("Memoria", "Focus changed — copied to clipboard");
                        } else if last.mode == "copied" {
                            notify("Memoria", "Copied to clipboard");
                        }
                        let (kind, label) = if last.guard_triggered {
                            (HudKind::Done, c::HUD_FOCUS_CHANGED.to_string())
                        } else if let Some(w) = &last.warning {
                            if w.contains("no speech") {
                                (HudKind::Error, c::HUD_NO_SPEECH.to_string())
                            } else {
                                (HudKind::Error, w.chars().take(48).collect())
                            }
                        } else if last.text.is_empty() {
                            (HudKind::Error, c::HUD_NO_SPEECH.to_string())
                        } else {
                            match last.mode.as_str() {
                                "copied" => (HudKind::Done, c::HUD_COPIED.to_string()),
                                _ => (HudKind::Done, c::HUD_INSERTED.to_string()),
                            }
                        };
                        transient = Some((kind, label, now + Duration::from_millis(1700)));
                    }
                }
                let snap2 = snap.clone();
                app.update_if(move |s, _| {
                    let changed =
                        s.snap.updated_ms != snap2.updated_ms || s.snap.phase != snap2.phase;
                    s.snap = snap2;
                    changed
                });
            }

            let (kind, label, secs, level, visible) = if snap.phase == Phase::Recording {
                let started = snap.started_ms.unwrap_or(snap.updated_ms);
                let secs = now_ms().saturating_sub(started) / 1000;
                let db = engine.level_dbfs();
                let level = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
                (
                    HudKind::Recording,
                    c::HUD_LISTENING.to_string(),
                    secs,
                    level,
                    true,
                )
            } else if phase_busy {
                (HudKind::Busy, c::HUD_TRANSCRIBING.to_string(), 0, 0.0, true)
            } else if let Some((k, l, until)) = &transient {
                if now < *until {
                    (*k, l.clone(), 0, 0.0, true)
                } else {
                    transient = None;
                    (HudKind::Done, String::new(), 0, 0.0, false)
                }
            } else {
                (HudKind::Done, String::new(), 0, 0.0, false)
            };

            if visible {
                if !shown {
                    hud.show();
                    shown = true;
                }
                let lvl_q = (level * 50.0).round() as u32;
                let key = (kind, label.clone(), secs, lvl_q);
                if last_hud.as_ref() != Some(&key) {
                    let label2 = label.clone();
                    hud.update(move |h, _| {
                        h.kind = kind;
                        h.label = label2;
                        h.elapsed_secs = secs;
                        h.level = level;
                    });
                    last_hud = Some(key);
                }
            } else if shown {
                hud.hide();
                shown = false;
                last_hud = None;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    });
}
