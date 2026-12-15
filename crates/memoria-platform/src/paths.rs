//! XDG-style paths on both Linux and macOS, with a hardened runtime fallback.

use std::path::PathBuf;

use memoria_core::error::{MemoriaError, Result};

#[derive(Debug, Clone)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub runtime_dir: PathBuf,
}

fn env_nonempty(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn home() -> PathBuf {
    env_nonempty("HOME").unwrap_or_else(|| PathBuf::from("."))
}

impl Paths {
    pub fn discover() -> Self {
        let home = home();
        let config_dir = env_nonempty("MEMORIA_CONFIG_DIR")
            .or_else(|| env_nonempty("XDG_CONFIG_HOME").map(|p| p.join("memoria")))
            .unwrap_or_else(|| home.join(".config").join("memoria"));
        let data_dir = env_nonempty("XDG_DATA_HOME")
            .map(|p| p.join("memoria"))
            .unwrap_or_else(|| home.join(".local").join("share").join("memoria"));
        let cache_dir = env_nonempty("XDG_CACHE_HOME")
            .map(|p| p.join("memoria"))
            .unwrap_or_else(|| home.join(".cache").join("memoria"));
        let runtime_dir = match env_nonempty("MEMORIA_RUNTIME_DIR") {
            Some(dir) => dir,
            None => match env_nonempty("XDG_RUNTIME_DIR") {
                Some(dir) => dir.join("memoria"),
                None => std::env::temp_dir().join(format!("memoria-{}", user_id())),
            },
        };
        Self {
            config_dir,
            data_dir,
            cache_dir,
            runtime_dir,
        }
    }

    /// Root for a test instance; never touches the real user directories.
    pub fn for_test(root: &std::path::Path) -> Self {
        Self {
            config_dir: root.join("config"),
            data_dir: root.join("data"),
            cache_dir: root.join("cache"),
            runtime_dir: root.join("run"),
        }
    }

    pub fn system_config(&self) -> Option<PathBuf> {
        env_nonempty("MEMORIA_SYSTEM_CONFIG")
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    pub fn db_file(&self) -> PathBuf {
        self.data_dir.join("history.sqlite3")
    }

    pub fn models_dir(&self) -> PathBuf {
        self.data_dir.join("models")
    }

    pub fn socket_path(&self) -> PathBuf {
        self.runtime_dir.join("memoria.sock")
    }

    pub fn lock_path(&self) -> PathBuf {
        self.runtime_dir.join("memoria.lock")
    }

    /// Ensure the runtime directory exists, is owned by the current user and
    /// is not accessible to other users. Refuses symlinks and foreign owners.
    pub fn ensure_runtime(&self) -> Result<()> {
        let dir = &self.runtime_dir;
        if dir.exists() {
            let meta = std::fs::symlink_metadata(dir)
                .map_err(|e| MemoriaError::Ipc(format!("runtime dir {}: {e}", dir.display())))?;
            if meta.file_type().is_symlink() {
                return Err(MemoriaError::Ipc(format!(
                    "runtime dir {} is a symlink",
                    dir.display()
                )));
            }
            if !meta.is_dir() {
                return Err(MemoriaError::Ipc(format!(
                    "runtime dir {} is not a directory",
                    dir.display()
                )));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::{MetadataExt, PermissionsExt};
                if meta.uid() != user_id() {
                    return Err(MemoriaError::Ipc(format!(
                        "runtime dir {} is not owned by you",
                        dir.display()
                    )));
                }
                if meta.mode() & 0o077 != 0 {
                    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(
                        |e| {
                            MemoriaError::Ipc(format!(
                                "cannot tighten runtime dir {}: {e}",
                                dir.display()
                            ))
                        },
                    )?;
                }
            }
        } else {
            std::fs::create_dir_all(dir).map_err(|e| {
                MemoriaError::Ipc(format!("cannot create runtime dir {}: {e}", dir.display()))
            })?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
            }
        }
        Ok(())
    }

    pub fn ensure_data(&self) -> Result<()> {
        std::fs::create_dir_all(&self.data_dir)?;
        std::fs::create_dir_all(self.models_dir())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ =
                std::fs::set_permissions(&self.data_dir, std::fs::Permissions::from_mode(0o700));
        }
        Ok(())
    }
}

fn user_id() -> u32 {
    // SAFETY: geteuid has no preconditions and cannot fail.
    #[cfg(unix)]
    unsafe {
        libc::geteuid()
    }
    #[cfg(not(unix))]
    {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_paths_are_isolated() {
        let dir = tempfile::tempdir().unwrap();
        let p = Paths::for_test(dir.path());
        assert!(p.config_file().starts_with(dir.path()));
        assert!(p.socket_path().starts_with(dir.path()));
    }

    #[test]
    fn ensure_runtime_creates_private_dir_and_tightens() {
        let dir = tempfile::tempdir().unwrap();
        let p = Paths::for_test(dir.path());
        p.ensure_runtime().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&p.runtime_dir)
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            );
            std::fs::set_permissions(&p.runtime_dir, std::fs::Permissions::from_mode(0o777))
                .unwrap();
            p.ensure_runtime().unwrap();
            assert_eq!(
                std::fs::metadata(&p.runtime_dir)
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            );
        }
    }

    #[test]
    fn runtime_dir_symlink_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let p = Paths::for_test(dir.path());
        let target = dir.path().join("target");
        std::fs::create_dir(&target).unwrap();
        std::os::unix::fs::symlink(&target, &p.runtime_dir).unwrap();
        assert!(p.ensure_runtime().is_err());
    }
}
