//! Model manifest and integrity verification.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{MemoriaError, Result};

pub const MANIFEST_TOML: &str = include_str!("../models.toml");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Engine {
    Whisper,
    ParakeetOnnx,
    ParakeetGgml,
}

impl Engine {
    pub fn supports_accel(self, backend: &str) -> bool {
        match self {
            Engine::Whisper => matches!(backend, "metal" | "vulkan" | "cuda" | "cpu"),
            Engine::ParakeetOnnx => matches!(backend, "coreml" | "rocm" | "cpu"),
            Engine::ParakeetGgml => matches!(backend, "cpu"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelSpec {
    pub id: String,
    pub name: String,
    pub engine: Engine,
    pub languages: Vec<String>,
    pub quant: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub url: String,
    pub upstream_rev: String,
    pub license: String,
    #[serde(default)]
    pub accelerated: Vec<String>,
    #[serde(default)]
    pub recommended: bool,
    #[serde(default)]
    pub notes: String,
}

impl ModelSpec {
    /// Whether the artifact is fully pinned (hash + URL present).
    pub fn is_downloadable(&self) -> bool {
        !self.sha256.is_empty() && !self.url.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelManifest {
    pub models: Vec<ModelSpec>,
}

impl ModelManifest {
    pub fn embedded() -> Self {
        let manifest: ModelManifest = toml::from_str(MANIFEST_TOML)
            .expect("embedded models.toml must parse; covered by a unit test");
        manifest
    }

    pub fn get(&self, id: &str) -> Option<&ModelSpec> {
        self.models.iter().find(|m| m.id == id)
    }
}

/// Compute the lowercase hex SHA-256 of a file. Streams in 64 KiB blocks so a
/// 600 MB model never lands in memory.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| MemoriaError::Model(format!("cannot open {}: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        use std::io::Read;
        let n = file
            .read(&mut buf)
            .map_err(|e| MemoriaError::Model(format!("cannot read {}: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Verify a model file against its pinned SHA-256. Returns the path on success.
pub fn verify_model_file(path: &Path, expected_sha256: &str) -> Result<PathBuf> {
    if expected_sha256.is_empty() {
        return Err(MemoriaError::Model(format!(
            "model at {} has no pinned sha256 in the manifest",
            path.display()
        )));
    }
    let actual = sha256_file(path)?;
    if !actual.eq_ignore_ascii_case(expected_sha256) {
        return Err(MemoriaError::Model(format!(
            "hash mismatch for {}: expected {expected_sha256}, got {actual}",
            path.display()
        )));
    }
    Ok(path.to_path_buf())
}

/// Locate a model file in the search directories: `<dir>/<id>/<filename>` or
/// `<dir>/<id>.bin` (flat GGML layouts). Returns the first existing path.
pub fn find_model_file(dirs: &[PathBuf], spec: &ModelSpec) -> Option<PathBuf> {
    let small = spec.id.to_lowercase();
    for dir in dirs {
        let candidates = [
            dir.join(&spec.id).join(format!("{}.bin", spec.id)),
            dir.join(format!("{}.bin", spec.id)),
            dir.join(&spec.id),
            dir.join(format!("ggml-{}.bin", small)),
        ];
        for c in candidates {
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_manifest_parses_and_has_one_default() {
        let m = ModelManifest::embedded();
        assert!(m.models.len() >= 3);
        let defaults: Vec<_> = m.models.iter().filter(|m| m.recommended).collect();
        assert_eq!(defaults.len(), 1);
        assert_eq!(defaults[0].id, "parakeet-tdt-v3-int8");
        for spec in &m.models {
            assert!(!spec.id.is_empty());
            assert!(!spec.name.is_empty());
            assert!(!spec.license.is_empty());
        }
    }

    #[test]
    fn hash_mismatch_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("m.bin");
        std::fs::write(&p, b"hello").unwrap();
        let expected = sha256_file(&p).unwrap();
        assert!(verify_model_file(&p, &expected).is_ok());
        assert!(verify_model_file(&p, &"0".repeat(64)).is_err());
        assert!(verify_model_file(&p, "").is_err());
    }
}
