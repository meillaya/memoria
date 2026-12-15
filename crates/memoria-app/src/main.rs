//! Memoria desktop app. The single product binary: `memoria <cmd>` runs the
//! CLI client, `memoria` opens the settings window, `memoria --background`
//! starts hidden (tray + HUD + compositor keybinding target).
#![forbid(unsafe_code)]

#[allow(dead_code)]
mod copy;
mod hud;
mod ipc;
mod poller;
mod state;
mod theme;
mod tray;
mod view;

use std::sync::Arc;
use std::time::Duration;

#[cfg(target_os = "macos")]
use memoria_core::config::Config;
use memoria_core::ipc::Request;
#[cfg(target_os = "macos")]
use memoria_core::ipc::StartOverrides;
use memoria_engine::{Engine, EngineHandle, TranscriberFactory};
use memoria_platform::Paths;
use memoria_platform::ipc::IpcServer;
use memoria_platform::lock::InstanceLock;
use rune::{App, AppSpec, OverlaySpec, ScreenEdge};
use state::{AppState, Page};

const CLI_COMMANDS: &[&str] = &[
    "toggle",
    "start",
    "stop",
    "cancel",
    "status",
    "history",
    "copy-last",
    "settings",
    "doctor",
    "quit",
    "models",
    "transcribe",
];

fn looks_like_cli(args: &[String]) -> bool {
    if args.len() < 2 {
        return false;
    }
    for a in args.iter().skip(1) {
        if a == "--json" {
            continue;
        }
        if matches!(a.as_str(), "--help" | "-h" | "--version" | "-V") {
            return true;
        }
        return CLI_COMMANDS.contains(&a.as_str());
    }
    false
}

fn is_headless(args: &[String]) -> bool {
    args.iter().skip(1).any(|a| {
        matches!(
            a.as_str(),
            "--snap"
                | "--tree"
                | "--script"
                | "--list-windows"
                | "--list-scenes"
                | "--trace"
                | "--strip"
                | "--video"
                | "--html"
                | "--desktop"
        )
    })
}

fn scene_onboarding(s: &mut AppState) {
    s.page = Page::Onboarding;
}
fn scene_general(s: &mut AppState) {
    s.page = Page::General;
}
fn scene_audio(s: &mut AppState) {
    s.page = Page::Audio;
}
fn scene_models(s: &mut AppState) {
    s.page = Page::Models;
}
fn scene_insertion(s: &mut AppState) {
    s.page = Page::Insertion;
}
fn scene_dictionary(s: &mut AppState) {
    s.page = Page::Dictionary;
}
fn scene_snippets(s: &mut AppState) {
    s.page = Page::Snippets;
}
fn scene_commands(s: &mut AppState) {
    s.page = Page::Commands;
}
fn scene_history(s: &mut AppState) {
    s.page = Page::History;
    s.history = vec![
        memoria_store::HistoryEntry {
            id: 2,
            ts: 1_797_369_000_000,
            text: "Remind me to send the invoice before Friday. ".into(),
            app_id: Some("zen".into()),
            app_name: None,
            duration_ms: Some(4120),
            latency_ms: Some(381),
            engine: Some("parakeet".into()),
            model: Some("parakeet-tdt-v3-int8".into()),
            inserted: true,
            mode: Some("typed".into()),
        },
        memoria_store::HistoryEntry {
            id: 1,
            ts: 1_797_365_400_000,
            text: "Add a note about the NixOS module to the README. ".into(),
            app_id: Some("code".into()),
            app_name: None,
            duration_ms: Some(3300),
            latency_ms: Some(402),
            engine: Some("parakeet".into()),
            model: Some("parakeet-tdt-v3-int8".into()),
            inserted: true,
            mode: Some("pasted".into()),
        },
    ];
}
fn scene_about(s: &mut AppState) {
    s.page = Page::About;
}

type Scene = (&'static str, fn(&mut AppState));

const SCENES: &[Scene] = &[
    ("onboarding", scene_onboarding),
    ("general", scene_general),
    ("audio", scene_audio),
    ("models", scene_models),
    ("insertion", scene_insertion),
    ("dictionary", scene_dictionary),
    ("snippets", scene_snippets),
    ("commands", scene_commands),
    ("history", scene_history),
    ("about", scene_about),
];

#[cfg(target_os = "macos")]
fn send_async(state: &AppState, request: Request) {
    if let Some(engine) = state.engine.clone() {
        std::thread::spawn(move || {
            let _ = engine.request(request);
        });
    }
}

#[cfg(target_os = "macos")]
fn on_toggle_shortcut(s: &mut AppState, _tx: &mut rune::Tx) {
    send_async(s, Request::Toggle);
}

#[cfg(target_os = "macos")]
fn on_hold_shortcut(s: &mut AppState, ev: rune::GlobalShortcutEvent, _tx: &mut rune::Tx) {
    match ev.phase {
        rune::ShortcutPhase::Pressed => send_async(
            s,
            Request::Start {
                overrides: StartOverrides::default(),
            },
        ),
        rune::ShortcutPhase::Released => send_async(s, Request::Stop),
    }
}

fn main() {
    let raw: Vec<String> = std::env::args().collect();
    if looks_like_cli(&raw) {
        // The CLI client locates this binary through MEMORIA_APP_BIN (set by
        // the dev shell) or by its own `memoria` file name.
        std::process::exit(memoria_cli::run_cli(raw));
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "memoria=info".into()),
        )
        .init();

    let headless = is_headless(&raw);
    let background = raw
        .iter()
        .skip(1)
        .any(|a| a == "--background" || a == "--hidden");

    let mut engine_handle: Option<EngineHandle> = None;
    let mut paths_opt: Option<Paths> = None;
    let mut lock: Option<InstanceLock> = None;
    let mut server_opt: Option<IpcServer> = None;

    if !headless {
        let paths = Paths::discover();
        if let Err(e) = paths.ensure_runtime() {
            eprintln!("memoria: {e}");
            std::process::exit(1);
        }
        match InstanceLock::acquire(&paths.lock_path()) {
            Ok(l) => lock = Some(l),
            Err(_) => {
                // Another instance owns the lock. A foreground launch asks it
                // to show settings; a background launch just exits.
                if !background {
                    let _ = memoria_platform::ipc::request(
                        &paths.socket_path(),
                        &Request::Settings { page: None },
                        Duration::from_secs(3),
                    );
                }
                return;
            }
        }
        let factory: TranscriberFactory = Arc::new(memoria_asr::create);
        let engine = match Engine::new(paths.clone(), factory, false) {
            Ok(e) => e,
            Err(e) => {
                eprintln!("memoria: {e}");
                std::process::exit(1);
            }
        };
        let handle = engine.handle();
        std::thread::spawn(move || engine.run());
        let server = match IpcServer::bind(&paths.runtime_dir) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("memoria: {e}");
                std::process::exit(1);
            }
        };
        engine_handle = Some(handle);
        paths_opt = Some(paths);
        server_opt = Some(server);
    }

    #[cfg(target_os = "macos")]
    let hotkeys = {
        let loaded = match &paths_opt {
            Some(p) => Config::load(p.system_config().as_deref(), &p.config_file())
                .map(|l| l.config)
                .unwrap_or_default(),
            None => Config::default(),
        };
        (
            loaded.hotkey.toggle.to_lowercase(),
            loaded.hotkey.push_to_talk.to_lowercase(),
        )
    };

    let state_engine = engine_handle.clone();
    let state_paths = paths_opt.clone();
    let spec = AppSpec {
        scenes: SCENES,
        ..AppSpec::without_init("Memoria", (920.0, 620.0), view::window)
    };
    let mut app: App<AppState> =
        spec.with_init(move || AppState::new(state_engine, state_paths, headless));
    if background {
        app = app.windowless();
    }
    #[cfg(target_os = "macos")]
    {
        // Menu-bar app: no Dock icon. Windows still show when opened.
        app = app.accessory();
        if !headless {
            // Register global shortcuts before any window is shown. Toggle uses
            // the configured chord; push-to-talk listens for Pressed/Released.
            let (toggle_accel, ptt_accel) = hotkeys;
            app = app.global_shortcut_named(
                &toggle_accel,
                "toggle-dictation",
                "Start or stop dictation",
                on_toggle_shortcut,
            );
            app = app.global_shortcut_hold(&ptt_accel, on_hold_shortcut);
        }
    }
    app = app.keep_running().on_close(|_, _| {});
    let app_handle = app.handle();
    let handle_for_state = app_handle.clone();
    app_handle.update(move |s, _| s.app_handle = Some(handle_for_state));
    let overlay = app.overlay(
        OverlaySpec::new("hud", (260.0, 56.0), hud::view)
            .edge(ScreenEdge::Top)
            .margin(16.0),
        hud::demo(),
    );
    let mut _tray = None;
    if let Some(engine) = &engine_handle
        && !headless
    {
        _tray = tray::install(engine.clone(), app_handle.clone());
        if let Some(server) = server_opt.take() {
            ipc::spawn(server, engine.clone(), app_handle.clone());
        }
        poller::spawn(app_handle.clone(), overlay.clone(), engine.clone());
        engine.warm();
    }
    app.run();
    drop(_tray);
    drop(lock);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cli_subcommand_is_dispatched() {
        for cmd in [
            "toggle",
            "start",
            "stop",
            "cancel",
            "status",
            "history",
            "copy-last",
            "settings",
            "doctor",
            "quit",
            "models",
            "transcribe",
        ] {
            assert!(
                looks_like_cli(&["memoria".into(), "--json".into(), cmd.into()]),
                "{cmd} must dispatch to the CLI"
            );
            assert!(looks_like_cli(&["memoria".into(), cmd.into()]));
        }
        assert!(!looks_like_cli(&["memoria".into()]));
        assert!(!looks_like_cli(&["memoria".into(), "--background".into()]));
        assert!(!looks_like_cli(&[
            "memoria".into(),
            "--snap".into(),
            "out.png".into()
        ]));
    }
}
