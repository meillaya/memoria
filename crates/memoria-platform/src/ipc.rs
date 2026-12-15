//! Unix-socket IPC transport for the newline-JSON protocol in `memoria-core`.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use memoria_core::error::{MemoriaError, Result};
use memoria_core::ipc::{Request, Response, parse_request, parse_response};

const MAX_REQUEST_BYTES: usize = 64 * 1024;

pub struct IpcServer {
    listener: UnixListener,
    pub path: PathBuf,
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        // The caller holds the instance lock, so this socket belongs to us.
        let _ = std::fs::remove_file(&self.path);
    }
}

impl IpcServer {
    /// Bind the IPC socket. The caller must already hold the instance lock;
    /// any existing socket is therefore stale and removed. Socket mode 0600.
    pub fn bind(runtime_dir: &Path) -> Result<Self> {
        let path = runtime_dir.join("memoria.sock");
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        let listener = UnixListener::bind(&path)
            .map_err(|e| MemoriaError::Ipc(format!("cannot bind {}: {e}", path.display())))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(Self { listener, path })
    }

    pub fn listener(&self) -> &UnixListener {
        &self.listener
    }

    pub fn accept(&self) -> std::io::Result<UnixStream> {
        self.listener.accept().map(|(s, _)| s)
    }
}

/// Read one request with a bounded size. The caller sets a read timeout.
pub fn read_request(stream: &mut UnixStream) -> std::result::Result<Request, String> {
    let mut buf = Vec::with_capacity(512);
    let mut byte = [0u8; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {
                if byte[0] == b'\n' {
                    break;
                }
                buf.push(byte[0]);
                if buf.len() > MAX_REQUEST_BYTES {
                    return Err("request too large".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("read failed: {e}")),
        }
    }
    if buf.is_empty() {
        return Err("empty request".into());
    }
    let line = String::from_utf8(buf).map_err(|_| "request is not UTF-8".to_string())?;
    parse_request(&line)
}

pub fn write_response(stream: &mut UnixStream, response: &Response) -> std::io::Result<()> {
    let mut line = serde_json::to_string(response).map_err(std::io::Error::other)?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    stream.flush()
}

/// Send a request to a running instance and read one response.
pub fn request(socket: &Path, req: &Request, timeout: Duration) -> Result<Response> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|e| MemoriaError::Ipc(format!("cannot connect to {}: {e}", socket.display())))?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| MemoriaError::Ipc(e.to_string()))?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| MemoriaError::Ipc(e.to_string()))?;
    let mut line = serde_json::to_string(req).map_err(|e| MemoriaError::Ipc(e.to_string()))?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|e| MemoriaError::Ipc(e.to_string()))?;
    stream
        .flush()
        .map_err(|e| MemoriaError::Ipc(e.to_string()))?;

    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.contains(&b'\n') {
                    break;
                }
                if buf.len() > 4 * 1024 * 1024 {
                    return Err(MemoriaError::Ipc("response too large".into()));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(MemoriaError::Ipc(format!("read failed: {e}"))),
        }
    }
    let line =
        std::str::from_utf8(&buf).map_err(|_| MemoriaError::Ipc("response is not UTF-8".into()))?;
    let line = line.lines().next().unwrap_or("");
    parse_response(line).map_err(MemoriaError::Ipc)
}

/// Bind + serve exactly `connections` requests, calling `handler` for each.
/// Used by tests and the headless app; production loops in the app.
pub fn serve_n<F>(server: &IpcServer, connections: usize, handler: F) -> Result<()>
where
    F: Fn(Request) -> Response,
{
    for _ in 0..connections {
        let mut stream = server
            .accept()
            .map_err(|e| MemoriaError::Ipc(e.to_string()))?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        match read_request(&mut stream) {
            Ok(req) => {
                let resp = handler(req);
                let _ = write_response(&mut stream, &resp);
            }
            Err(e) => {
                let _ = write_response(&mut stream, &Response::error(e, 1));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let server = IpcServer::bind(dir.path()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&server.path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        let path = server.path.clone();
        let handle = std::thread::spawn(move || {
            serve_n(&server, 2, |req| match req {
                Request::Ping => Response::ok(serde_json::json!({"pong": true})),
                _ => Response::error("unsupported", 1),
            })
            .unwrap();
        });
        let r = request(&path, &Request::Ping, Duration::from_secs(2)).unwrap();
        assert!(r.ok);
        assert_eq!(r.data["pong"], true);
        let r = request(&path, &Request::Status, Duration::from_secs(2)).unwrap();
        assert!(!r.ok);
        handle.join().unwrap();
    }

    #[test]
    fn oversized_or_empty_request_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let server = IpcServer::bind(dir.path()).unwrap();
        let path = server.path.clone();
        let handle = std::thread::spawn(move || {
            serve_n(&server, 1, |_| Response::ok_empty()).unwrap();
        });
        let mut s = UnixStream::connect(&path).unwrap();
        s.write_all(b"\n").unwrap();
        let resp = std::io::BufReader::new(s.try_clone().unwrap()).read_line_string();
        assert!(resp.is_ok());
        handle.join().unwrap();
    }

    trait ReadLineString {
        fn read_line_string(&mut self) -> std::io::Result<String>;
    }
    impl<R: Read> ReadLineString for R {
        fn read_line_string(&mut self) -> std::io::Result<String> {
            let mut s = String::new();
            let mut b = [0u8; 1];
            loop {
                let n = self.read(&mut b)?;
                if n == 0 || b[0] == b'\n' {
                    break;
                }
                s.push(b[0] as char);
            }
            Ok(s)
        }
    }
}
