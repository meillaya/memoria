//! IPC server thread for the GUI app. Settings opens the window; everything
//! else is forwarded to the engine handle.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use memoria_core::ipc::{Request, Response};
use memoria_engine::EngineHandle;
use memoria_platform::ipc as transport;
use rune::AppHandle;

use crate::state::{AppState, Page};

pub fn spawn(server: transport::IpcServer, engine: EngineHandle, app: AppHandle<AppState>) {
    let shutdown = Arc::new(AtomicBool::new(false));
    std::thread::spawn(move || {
        let listener = match server.listener().try_clone() {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("ipc listener clone failed: {e}");
                return;
            }
        };
        if let Err(e) = listener.set_nonblocking(true) {
            tracing::warn!("ipc nonblocking failed: {e}");
            return;
        }
        while !shutdown.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let engine = engine.clone();
                    let app = app.clone();
                    let shutdown = shutdown.clone();
                    std::thread::spawn(move || {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
                        let response = match transport::read_request(&mut stream) {
                            Ok(req) => handle(req, &engine, &app, &shutdown),
                            Err(e) => Response::error(e, 1),
                        };
                        let _ = transport::write_response(&mut stream, &response);
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(25))
                }
                Err(e) => {
                    tracing::warn!("ipc accept failed: {e}");
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    });
}

fn handle(
    req: Request,
    engine: &EngineHandle,
    app: &AppHandle<AppState>,
    shutdown: &Arc<AtomicBool>,
) -> Response {
    match req {
        Request::Settings { page } => {
            if let Some(p) = page.as_deref().and_then(Page::from_key) {
                app.update(move |s, _| {
                    s.page = p;
                    s.status = None;
                    if p == Page::History || p == Page::Models {
                        s.refresh_history();
                        s.refresh_models();
                    }
                });
            }
            app.open();
            Response::ok(serde_json::json!({"page": page}))
        }
        Request::Shutdown => {
            let resp = engine.request(Request::Shutdown);
            shutdown.store(true, Ordering::SeqCst);
            app.quit();
            resp
        }
        other => engine.request(other),
    }
}
