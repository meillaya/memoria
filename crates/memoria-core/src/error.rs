//! Error types shared across Memoria crates.

use std::path::PathBuf;

/// Top-level error type. Every variant carries enough context for a user-facing
/// message: the UI never has to guess what went wrong.
#[derive(Debug, thiserror::Error)]
pub enum MemoriaError {
    #[error("configuration error in {path}: {message}")]
    Config { path: PathBuf, message: String },

    #[error("model error: {0}")]
    Model(String),

    #[error("audio error: {0}")]
    Audio(String),

    #[error("transcription error: {0}")]
    Transcription(String),

    #[error("insertion error: {0}")]
    Insertion(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("ipc error: {0}")]
    Ipc(String),

    #[error("invalid state transition: {0}")]
    State(String),

    #[error("i/o error: {0}")]
    Io(String),
}

impl From<std::io::Error> for MemoriaError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

pub type Result<T> = std::result::Result<T, MemoriaError>;
