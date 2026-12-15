//! ASR adapters for Memoria, backed by `transcribe-rs` 0.3 (Whisper via
//! whisper.cpp; Parakeet TDT via ONNX Runtime).
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::time::Instant;

use memoria_core::config::{AsrConfig, ComputeMode, Config};
use memoria_core::error::{MemoriaError, Result};
use memoria_core::models::{Engine, ModelManifest, find_model_file};
use memoria_engine::{Transcriber, Transcription};
use transcribe_rs::SpeechModel;

/// True when this build links a GPU Whisper backend.
pub fn gpu_whisper_built() -> bool {
    cfg!(any(feature = "vulkan", target_os = "macos"))
}

/// Build the configured transcriber. `model_dirs` are searched in order for
/// manifest ids; a path (`/.../model.bin` or an ONNX model directory) bypasses
/// the manifest.
pub fn create(cfg: &Config, model_dirs: &[PathBuf]) -> Result<Box<dyn Transcriber>> {
    let requested = cfg.asr.model.trim();
    if requested.is_empty() {
        return Err(MemoriaError::Model(
            "no model configured (asr.model is empty)".into(),
        ));
    }
    let manifest = ModelManifest::embedded();

    // 1. Explicit path or manifest id resolution.
    let (engine, model_ref): (Engine, PathBuf) = if requested.contains('/')
        || requested.contains(std::path::MAIN_SEPARATOR)
    {
        let p = PathBuf::from(shellexpand_home(requested));
        if !p.exists() {
            return Err(MemoriaError::Model(format!(
                "model path does not exist: {}",
                p.display()
            )));
        }
        let engine = infer_engine(&p);
        (engine, p)
    } else {
        let spec = manifest.get(requested).ok_or_else(|| {
            MemoriaError::Model(format!(
                "unknown model {requested:?}; try `memoria models list`"
            ))
        })?;
        match spec.engine {
            Engine::Whisper => {
                let path = find_model_file(model_dirs, spec).ok_or_else(|| {
                    MemoriaError::Model(format!(
                        "model {} is not installed; download it in Settings → Models",
                        spec.id
                    ))
                })?;
                (Engine::Whisper, path)
            }
            Engine::ParakeetOnnx => {
                let dir = find_parakeet_dir(model_dirs, &spec.id).ok_or_else(|| {
                    MemoriaError::Model(format!(
                        "model {} is not installed; download it in Settings → Models",
                        spec.id
                    ))
                })?;
                (Engine::ParakeetOnnx, dir)
            }
            Engine::ParakeetGgml => {
                return Err(MemoriaError::Model(
                    "parakeet-ggml is a whisper.cpp 1.9.6 path and is not wired into transcribe-rs; use parakeet-tdt-v3-int8 (ONNX)".into(),
                ));
            }
        }
    };

    let compute = cfg.asr.compute;
    match engine {
        Engine::Whisper => load_whisper(&model_ref, &cfg.asr, compute, requested.to_string()),
        Engine::ParakeetOnnx => load_parakeet(&model_ref, requested.to_string()),
        Engine::ParakeetGgml => unreachable!("handled above"),
    }
}

fn infer_engine(path: &Path) -> Engine {
    if path.is_dir() {
        Engine::ParakeetOnnx
    } else {
        Engine::Whisper
    }
}

fn shellexpand_home(p: &str) -> String {
    if let Some(rest) = p.strip_prefix("~/")
        && let Ok(home) = std::env::var("HOME")
    {
        return format!("{home}/{rest}");
    }
    p.to_string()
}

/// A Parakeet ONNX model is a directory with `nemo128.onnx`, `vocab.txt` and
/// `encoder-model[.int8].onnx` + `decoder_joint-model[.int8].onnx`.
pub fn is_parakeet_dir(dir: &Path) -> bool {
    dir.is_dir()
        && (dir.join("encoder-model.int8.onnx").exists() || dir.join("encoder-model.onnx").exists())
        && (dir.join("decoder_joint-model.int8.onnx").exists()
            || dir.join("decoder_joint-model.onnx").exists())
        && dir.join("nemo128.onnx").exists()
        && dir.join("vocab.txt").exists()
}

fn find_parakeet_dir(dirs: &[PathBuf], id: &str) -> Option<PathBuf> {
    for d in dirs {
        let candidates = [d.join(id), d.join(format!("{id}.onnx")), d.to_path_buf()];
        for c in candidates {
            if is_parakeet_dir(&c) {
                return Some(c);
            }
        }
    }
    None
}

struct WhisperAsr {
    engine: transcribe_rs::whisper_cpp::WhisperEngine,
    model: String,
    threads: i32,
}

impl Transcriber for WhisperAsr {
    fn engine(&self) -> String {
        "whisper".into()
    }

    fn model(&self) -> String {
        self.model.clone()
    }

    fn transcribe(
        &mut self,
        samples: &[f32],
        language: &str,
        prompt: Option<&str>,
    ) -> Result<Transcription> {
        let t0 = Instant::now();
        let lang = if language.trim().is_empty() || language.eq_ignore_ascii_case("auto") {
            None
        } else {
            Some(language.to_string())
        };
        let params = transcribe_rs::whisper_cpp::WhisperInferenceParams {
            language: lang,
            n_threads: self.threads,
            initial_prompt: prompt.map(|p| p.to_string()),
            // Push-to-talk: never carry decoder context from a previous utterance.
            no_context: true,
            ..Default::default()
        };
        let res = self
            .engine
            .transcribe_with(samples, &params)
            .map_err(|e| MemoriaError::Transcription(format!("whisper: {e}")))?;
        Ok(Transcription {
            text: res.text.trim().to_string(),
            asr_ms: t0.elapsed().as_millis() as u64,
        })
    }
}

fn load_whisper(
    model: &Path,
    asr: &AsrConfig,
    compute: ComputeMode,
    model_id: String,
) -> Result<Box<dyn Transcriber>> {
    let use_gpu = match compute {
        ComputeMode::Cpu => false,
        ComputeMode::Gpu => true,
        ComputeMode::Auto => gpu_whisper_built(),
    };
    let threads = if asr.threads == 0 {
        std::thread::available_parallelism()
            .map(|n| n.get().min(8))
            .unwrap_or(4) as i32
    } else {
        asr.threads as i32
    };
    let params = transcribe_rs::whisper_cpp::WhisperLoadParams {
        use_gpu,
        ..Default::default()
    };
    let engine = transcribe_rs::whisper_cpp::WhisperEngine::load_with_params(model, params)
        .map_err(|e| {
            MemoriaError::Model(format!(
                "cannot load whisper model {}: {e}",
                model.display()
            ))
        })?;
    tracing::info!(model = %model_id, gpu = use_gpu, threads, "whisper model loaded");
    let _ = compute;
    Ok(Box::new(WhisperAsr {
        engine,
        model: model_id,
        threads,
    }))
}

struct ParakeetAsr {
    model: transcribe_rs::onnx::parakeet::ParakeetModel,
    model_id: String,
}

impl Transcriber for ParakeetAsr {
    fn engine(&self) -> String {
        "parakeet".into()
    }

    fn model(&self) -> String {
        self.model_id.clone()
    }

    fn transcribe(
        &mut self,
        samples: &[f32],
        _language: &str,
        _prompt: Option<&str>,
    ) -> Result<Transcription> {
        let t0 = Instant::now();
        let res = self
            .model
            .transcribe(samples, &transcribe_rs::TranscribeOptions::default())
            .map_err(|e| MemoriaError::Transcription(format!("parakeet: {e}")))?;
        Ok(Transcription {
            text: res.text.trim().to_string(),
            asr_ms: t0.elapsed().as_millis() as u64,
        })
    }
}

fn load_parakeet(dir: &Path, model_id: String) -> Result<Box<dyn Transcriber>> {
    use transcribe_rs::onnx::Quantization;
    let quant = if dir.join("encoder-model.int8.onnx").exists() {
        Quantization::Int8
    } else {
        Quantization::FP32
    };
    let model = transcribe_rs::onnx::parakeet::ParakeetModel::load(dir, &quant).map_err(|e| {
        MemoriaError::Model(format!("cannot load parakeet model {}: {e}", dir.display()))
    })?;
    tracing::info!(model = %model_id, dir = %dir.display(), "parakeet model loaded");
    Ok(Box::new(ParakeetAsr { model, model_id }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parakeet_dir_detection() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_parakeet_dir(dir.path()));
        for f in [
            "encoder-model.int8.onnx",
            "decoder_joint-model.int8.onnx",
            "nemo128.onnx",
            "vocab.txt",
        ] {
            std::fs::write(dir.path().join(f), b"x").unwrap();
        }
        assert!(is_parakeet_dir(dir.path()));
    }

    #[test]
    fn missing_model_is_a_clean_error() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::default();
        let err = match create(&cfg, &[dir.path().to_path_buf()]) {
            Ok(_) => panic!("missing model must fail"),
            Err(e) => e,
        };
        assert!(
            err.to_string().contains("not installed") || err.to_string().contains("model"),
            "{err}"
        );
    }
}
