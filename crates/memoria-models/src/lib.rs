//! Explicit model downloads with SHA-256 verification. This is the only code
//! that talks to the network, and it only runs when the user presses Download
//! (or `memoria models download`).
#![forbid(unsafe_code)]

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use memoria_core::error::{MemoriaError, Result};
use memoria_core::models::{Engine, ModelSpec, sha256_file};
use sha2::{Digest, Sha256};

/// Download and install a manifest model into `models_dir`.
/// - Whisper: `<models_dir>/<id>.bin`
/// - Parakeet ONNX: `<models_dir>/<id>/` (extracted zip)
///
/// Returns the installed file or directory.
pub fn install(spec: &ModelSpec, models_dir: &Path) -> Result<PathBuf> {
    if !spec.is_downloadable() {
        return Err(MemoriaError::Model(format!(
            "model {} has no pinned download in the manifest",
            spec.id
        )));
    }
    std::fs::create_dir_all(models_dir)?;
    let part = models_dir.join(format!(".{}.part", spec.id));
    let result = download_verified(spec, &part);
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    match spec.engine {
        Engine::Whisper => {
            let out = models_dir.join(format!("{}.bin", spec.id));
            std::fs::rename(&part, &out)?;
            Ok(out)
        }
        Engine::ParakeetOnnx => {
            let out_dir = models_dir.join(&spec.id);
            if out_dir.exists() {
                std::fs::remove_dir_all(&out_dir)?;
            }
            std::fs::create_dir_all(&out_dir)?;
            extract_zip(&part, &out_dir)?;
            flatten_top_dir(&out_dir)?;
            let _ = std::fs::remove_file(&part);
            Ok(out_dir)
        }
        Engine::ParakeetGgml => {
            let out = models_dir.join(format!("{}.bin", spec.id));
            std::fs::rename(&part, &out)?;
            Ok(out)
        }
    }
}

fn download_verified(spec: &ModelSpec, dest: &Path) -> Result<()> {
    tracing::info!(model = %spec.id, url = %spec.url, "downloading model");
    let mut resp = ureq::get(&spec.url)
        .call()
        .map_err(|e| MemoriaError::Model(format!("download failed for {}: {e}", spec.id)))?;
    if let Some(len) = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        && spec.size_bytes > 0
        && len != spec.size_bytes
    {
        return Err(MemoriaError::Model(format!(
            "size mismatch for {}: server says {len} bytes, manifest says {}",
            spec.id, spec.size_bytes
        )));
    }
    let mut file = File::create(dest)?;
    let mut hasher = Sha256::new();
    let mut reader = resp.body_mut().as_reader();
    let mut buf = [0u8; 256 * 1024];
    let mut total: u64 = 0;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| MemoriaError::Model(format!("download read failed: {e}")))?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > 3 * 1024 * 1024 * 1024 {
            return Err(MemoriaError::Model("download exceeds 3 GB limit".into()));
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])?;
    }
    file.sync_all()?;
    drop(file);
    let actual = hex::encode(hasher.finalize());
    if !actual.eq_ignore_ascii_case(&spec.sha256) {
        return Err(MemoriaError::Model(format!(
            "hash mismatch for {}: expected {}, got {actual}",
            spec.id, spec.sha256
        )));
    }
    if spec.size_bytes > 0 && total != spec.size_bytes {
        return Err(MemoriaError::Model(format!(
            "size mismatch for {}: got {total} bytes, expected {}",
            spec.id, spec.size_bytes
        )));
    }
    Ok(())
}

fn extract_zip(zip_path: &Path, out_dir: &Path) -> Result<()> {
    let file = File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| MemoriaError::Model(format!("invalid model archive: {e}")))?;
    let mut extracted = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| MemoriaError::Model(format!("archive entry: {e}")))?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            return Err(MemoriaError::Model(
                "archive contains an unsafe path".into(),
            ));
        };
        if entry.is_dir() {
            std::fs::create_dir_all(out_dir.join(&rel))?;
            continue;
        }
        if entry.size() > 2 * 1024 * 1024 * 1024 {
            return Err(MemoriaError::Model("archive entry too large".into()));
        }
        let target = out_dir.join(&rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = File::create(&target)?;
        std::io::copy(&mut entry, &mut out)?;
        extracted += entry.size();
        if extracted > 3 * 1024 * 1024 * 1024 {
            return Err(MemoriaError::Model("extracted model exceeds 3 GB".into()));
        }
    }
    Ok(())
}

/// Archives often wrap files in a single top-level directory; transcribe-rs
/// expects the ONNX files at the model directory root.
fn flatten_top_dir(out_dir: &Path) -> Result<()> {
    if out_dir.join("encoder-model.int8.onnx").exists()
        || out_dir.join("encoder-model.onnx").exists()
    {
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(out_dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !n.starts_with("._") && n != ".DS_Store")
        })
        .collect();
    if entries.len() == 1 && entries[0].is_dir() {
        let inner = entries.remove(0);
        let children: Vec<PathBuf> = std::fs::read_dir(&inner)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        for child in children {
            if let Some(name) = child.file_name() {
                let target = out_dir.join(name);
                if target.exists() {
                    if target.is_dir() {
                        std::fs::remove_dir_all(&target)?;
                    } else {
                        std::fs::remove_file(&target)?;
                    }
                }
                std::fs::rename(&child, &target)?;
            }
        }
        let _ = std::fs::remove_dir(&inner);
    }
    Ok(())
}

/// Verify an installed model file against its manifest hash.
pub fn verify_installed(spec: &ModelSpec, path: &Path) -> Result<()> {
    if !spec.sha256.is_empty() && spec.engine == Engine::Whisper {
        let actual = sha256_file(path)?;
        if !actual.eq_ignore_ascii_case(&spec.sha256) {
            return Err(MemoriaError::Model(format!(
                "hash mismatch for {}: expected {}, got {actual}",
                spec.id, spec.sha256
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use memoria_core::models::ModelManifest;

    #[test]
    fn manifest_has_a_downloadable_default_and_parakeet() {
        let m = ModelManifest::embedded();
        let d = m.get("whisper-large-v3-turbo-q5_0").unwrap();
        assert!(d.is_downloadable());
        let p = m.get("parakeet-tdt-v3-int8").unwrap();
        assert!(p.is_downloadable());
        assert_eq!(p.size_bytes, 463_415_355);
        assert!(p.sha256.len() == 64);
    }

    #[test]
    fn download_rejects_non_downloadable_spec() {
        let dir = tempfile::tempdir().unwrap();
        let m = ModelManifest::embedded();
        let p = m.get("parakeet-tdt-v3-int8").unwrap().clone();
        let mut bad = p;
        bad.url.clear();
        let err = install(&bad, dir.path()).unwrap_err();
        assert!(err.to_string().contains("no pinned download"));
    }
}
