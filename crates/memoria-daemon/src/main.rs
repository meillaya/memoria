//! `memoria-headless`: the engine + IPC server without the Rune UI. Used for
//! development, tests and as a fallback on machines without a GPU. The product
//! binary merges this with `memoria-app`.
#![forbid(unsafe_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use memoria_core::ipc::{Request, Response};
use memoria_engine::{Engine, EngineHandle};
use memoria_platform::lock::InstanceLock;
use memoria_platform::{Paths, ipc as ipc_transport};

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "memoria=info".into()),
        )
        .init();
    if let Err(e) = run() {
        eprintln!("memoria-headless: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let paths = Paths::discover();
    paths.ensure_runtime().map_err(|e| e.to_string())?;
    let _lock = InstanceLock::acquire(&paths.lock_path()).map_err(|e| e.to_string())?;
    let server = ipc_transport::IpcServer::bind(&paths.runtime_dir).map_err(|e| e.to_string())?;

    let factory: memoria_engine::TranscriberFactory = Arc::new(memoria_asr::create);
    let engine = Engine::new(paths.clone(), factory, false).map_err(|e| e.to_string())?;
    let handle: EngineHandle = engine.handle();
    let shutdown = Arc::new(AtomicBool::new(false));

    let engine_thread = std::thread::spawn(move || engine.run());
    tracing::info!("memoria-headless listening on {}", server.path.display());

    let listener = server.listener().try_clone().map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    while !shutdown.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let handle = handle.clone();
                let shutdown = shutdown.clone();
                std::thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
                    let response = match ipc_transport::read_request(&mut stream) {
                        Ok(req) => {
                            let is_shutdown = matches!(req, Request::Shutdown);
                            let resp = handle.request(req);
                            if is_shutdown {
                                shutdown.store(true, Ordering::SeqCst);
                            }
                            resp
                        }
                        Err(e) => Response::error(e, 1),
                    };
                    let _ = ipc_transport::write_response(&mut stream, &response);
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(25))
            }
            Err(e) => {
                tracing::warn!("accept failed: {e}");
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    let _ = engine_thread.join();
    Ok(())
}
