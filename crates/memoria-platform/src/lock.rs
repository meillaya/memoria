//! Single-instance lock (flock). The lock is released when the file closes, so
//! a crashed process never leaves a stale lock behind.

use std::fs::{File, OpenOptions};
use std::path::Path;

use memoria_core::error::{MemoriaError, Result};

pub struct InstanceLock {
    _file: File,
}

impl InstanceLock {
    /// Acquire the exclusive lock or fail with `AlreadyRunning`.
    pub fn acquire(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            // SAFETY: flock(2) only needs a valid open fd; the fd is owned by
            // `file` and stays open for the lifetime of the lock guard. The
            // platform crate is the only place allowed audited unsafe (see
            // lib.rs); core and UI crates forbid it.
            let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if rc != 0 {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::WouldBlock {
                    return Err(MemoriaError::Ipc(format!(
                        "another instance is running (lock {})",
                        path.display()
                    )));
                }
                return Err(MemoriaError::Ipc(format!("flock failed: {err}")));
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(Self { _file: file })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_lock_fails_until_first_drops() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("memoria.lock");
        let l1 = InstanceLock::acquire(&p).unwrap();
        assert!(InstanceLock::acquire(&p).is_err());
        drop(l1);
        let _l2 = InstanceLock::acquire(&p).unwrap();
    }
}
