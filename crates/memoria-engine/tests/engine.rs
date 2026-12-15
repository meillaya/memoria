//! Engine startup and handle tests that do not touch audio, models or the
//! desktop: retained history, config loading, status/history IPC.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use memoria_core::config::Config;
use memoria_core::ipc::{Request, Response};
use memoria_core::models::ModelManifest;
use memoria_core::state::Phase;
use memoria_engine::{Engine, EngineHandle, TranscriberFactory};
use memoria_platform::Paths;

fn unused_factory() -> TranscriberFactory {
    Arc::new(|_, _| {
        Err(memoria_core::error::MemoriaError::Model(
            "unused in this test".into(),
        ))
    })
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn setup(retention_days: u32) -> (tempfile::TempDir, Paths) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::for_test(dir.path());
    paths.ensure_data().unwrap();
    std::fs::create_dir_all(&paths.config_dir).unwrap();
    std::fs::write(
        paths.config_file(),
        format!(
            "[history]\nretention_days = {retention_days}\n[asr]\nmodel = \"whisper-tiny-en\"\n[general]\ndry_run = true\n"
        ),
    )
    .unwrap();
    (dir, paths)
}

fn build(paths: &Paths) -> (Engine, EngineHandle) {
    let engine = Engine::new(paths.clone(), unused_factory(), false).unwrap();
    let handle = engine.handle();
    (engine, handle)
}

#[test]
fn startup_prunes_history_older_than_retention() {
    let (dir, paths) = setup(7);
    // Seed the database before the engine starts.
    let history = memoria_store::History::open(&paths.db_file()).unwrap();
    let now = now_ms();
    history
        .insert(&memoria_store::NewEntry {
            ts: now - 30 * 24 * 60 * 60 * 1000,
            text: "old entry".into(),
            ..Default::default()
        })
        .unwrap();
    history
        .insert(&memoria_store::NewEntry {
            ts: now - 60_000,
            text: "recent entry".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(history.count().unwrap(), 2);
    drop(history);

    let (_engine, handle) = build(&paths);
    let entries = handle.request(Request::History {
        query: None,
        limit: Some(10),
        offset: None,
    });
    let Response { ok, data, .. } = entries;
    assert!(ok);
    let list = data["entries"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0]["text"], "recent entry");
    drop(dir);
}

#[test]
fn status_and_doctor_report_config_and_idle_state() {
    let (_dir, paths) = setup(30);
    let (_engine, handle) = build(&paths);
    let status = handle.request(Request::Status);
    assert!(status.ok);
    assert_eq!(status.data["phase"], serde_json::json!(Phase::Idle));
    assert_eq!(status.data["model"], "whisper-tiny-en");
    assert!(status.data["last"].is_null());

    let doctor = handle.request(Request::Doctor);
    assert!(doctor.ok);
    assert_eq!(doctor.data["platform"], std::env::consts::OS);
    assert_eq!(doctor.data["model"], "whisper-tiny-en");
    assert!(doctor.data["config"]["ok"].as_bool().unwrap());
    assert!(doctor.data["models"]["manifest"].as_u64().unwrap() >= 3);
    let names = doctor.data["models"]["installed"].as_array().unwrap();
    assert!(
        names.is_empty(),
        "temp model dir should be empty: {names:?}"
    );

    let ping = handle.request(Request::Ping);
    assert!(ping.ok);
    assert_eq!(ping.data["pong"], true);
}

#[test]
fn default_config_points_at_a_manifest_model() {
    let cfg = Config::default();
    let manifest = ModelManifest::embedded();
    let spec = manifest
        .get(&cfg.asr.model)
        .expect("default model must be in the manifest");
    assert!(spec.recommended);
    assert!(spec.is_downloadable());
}

#[test]
fn invalid_config_fails_engine_creation_with_location() {
    let (_dir, paths) = setup(30);
    std::fs::write(paths.config_file(), "[vad]\nthreshold_dbfs = 5.0\n").unwrap();
    let err = Engine::new(paths.clone(), unused_factory(), false)
        .err()
        .expect("invalid config must fail");
    assert!(err.to_string().contains("threshold_dbfs"), "{err}");
}
