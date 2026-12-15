//! Integration tests for injection planning + focus guard with fake `niri`,
//! `wtype`, `wl-copy` and `wl-paste` commands. Runs in its own process, so
//! setting PATH/FAKE_LOG is safe.
#![allow(unsafe_code)]

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use memoria_core::config::InsertionConfig;
use memoria_core::state::WindowRef;
use memoria_insert::inject_text;

fn write_script(dir: &std::path::Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

struct Fake {
    _dir: tempfile::TempDir,
    log: PathBuf,
}

impl Fake {
    fn new(niri_json: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("log.txt");
        let bindir = dir.path().join("bin");
        std::fs::create_dir(&bindir).unwrap();
        write_script(
            &bindir,
            "niri",
            &format!(
                "#!/bin/sh\necho \"niri $*\" >> \"$FAKE_LOG\"\necho '{}'\n",
                niri_json
            ),
        );
        write_script(
            &bindir,
            "wl-copy",
            "#!/bin/sh\np=$(cat)\necho \"wl-copy:$p\" >> \"$FAKE_LOG\"\nexit 0\n",
        );
        write_script(
            &bindir,
            "wl-paste",
            "#!/bin/sh\necho \"wl-paste:$*\" >> \"$FAKE_LOG\"\nprintf 'previous-clipboard'\nexit 0\n",
        );
        write_script(
            &bindir,
            "wtype",
            "#!/bin/sh\necho \"wtype:$*\" >> \"$FAKE_LOG\"\nexit 0\n",
        );
        let path = format!(
            "{}:{}",
            bindir.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        // SAFETY: this integration test is a separate process and sets these
        // variables before any threads are spawned.
        unsafe {
            std::env::set_var("PATH", &path);
            std::env::set_var("FAKE_LOG", &log);
            std::env::set_var("NIRI_SOCKET", "/tmp/fake-niri.sock");
            // Force the native Wayland injector to fail so the fake wtype
            // fallback is exercised (never touch the real session).
            std::env::set_var("WAYLAND_DISPLAY", "memoria-test-no-display");
        }
        Self { _dir: dir, log }
    }

    fn log(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

fn cfg() -> InsertionConfig {
    InsertionConfig::default()
}

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn focus_changed_copies_instead_of_typing() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _fake = Fake::new(r#"{"id":2,"app_id":"zen","title":"other","pid":10}"#);
    let start = WindowRef {
        app_id: Some("zen".into()),
        window_id: Some(1),
        ..Default::default()
    };
    let out = inject_text("hello world", &cfg(), Some(&start));
    assert!(out.guard_triggered, "{out:?}");
    assert_eq!(out.mode, "copied");
    assert!(out.ok);
    let log = _fake.log();
    assert!(log.contains("wl-copy:hello world"), "{log}");
    assert!(
        !log.contains("wtype"),
        "must not type into the new window: {log}"
    );

    // Without the guard, the same change would paste/type.
    let mut c = cfg();
    c.focus_guard = false;
    let out = inject_text("hello world", &c, Some(&start));
    assert!(!out.guard_triggered);
    assert_eq!(out.mode, "pasted", "{out:?}");
}

#[test]
fn chromium_app_pastes_with_restore_and_restores_clipboard() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _fake = Fake::new(r#"{"id":1,"app_id":"zen","title":"t","pid":10}"#);
    let start = WindowRef {
        app_id: Some("zen".into()),
        window_id: Some(1),
        ..Default::default()
    };
    let out = inject_text("hello world", &cfg(), Some(&start));
    assert!(out.ok, "{out:?}");
    assert_eq!(out.mode, "pasted", "{out:?}");
    let log = _fake.log();
    assert!(log.contains("wl-copy:hello world"), "{log}");
    assert!(log.contains("wtype:-M ctrl -k v -m ctrl"), "{log}");
    // clipboard restored to what wl-paste returned
    assert!(log.contains("wl-copy:previous-clipboard"), "{log}");
}

#[test]
fn plain_app_types_directly() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _fake = Fake::new(r#"{"id":1,"app_id":"org.gnome.TextEditor","title":"t","pid":10}"#);
    let start = WindowRef {
        app_id: Some("org.gnome.TextEditor".into()),
        window_id: Some(1),
        ..Default::default()
    };
    let out = inject_text("hello world", &cfg(), Some(&start));
    assert!(out.ok, "{out:?}");
    assert_eq!(out.mode, "typed", "{out:?}");
    let log = _fake.log();
    assert!(log.contains("wtype:-- hello world"), "{log}");
    assert!(!log.contains("wl-copy"), "{log}");
}

#[test]
fn unknown_focus_with_guard_copies() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _fake = Fake::new(r#"{"id":9,"app_id":"zen","title":"t","pid":10}"#);
    let out = inject_text("text", &cfg(), None);
    // No start focus: guard cannot compare, so normal planning applies (zen → paste).
    assert_eq!(out.mode, "pasted");
    // An unavailable focus probe with a start window must copy, not guess.
    let start = WindowRef {
        app_id: Some("zen".into()),
        window_id: Some(1),
        ..Default::default()
    };
    // Force unavailable by pointing at a failing fake niri.
    let dir = tempfile::tempdir().unwrap();
    let bindir = dir.path().join("bin");
    std::fs::create_dir(&bindir).unwrap();
    write_script(&bindir, "niri", "#!/bin/sh\nexit 1\n");
    let path = format!(
        "{}:{}",
        bindir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    // SAFETY: single-threaded test process.
    unsafe { std::env::set_var("PATH", &path) };
    let out = inject_text("text", &cfg(), Some(&start));
    assert!(out.guard_triggered, "{out:?}");
    assert_eq!(out.mode, "copied");
}
