//! The dictation engine: owns the recording/transcription/insertion state
//! machine on a dedicated thread, exposes a shared snapshot for the UI and IPC
//! handlers, and never blocks status queries during ASR.
#![forbid(unsafe_code)]

pub mod handle;
mod llm;
pub mod service;

pub use handle::{EngineHandle, Snapshot, TranscriptionResult};
pub use service::{
    DEFAULT_PROMPT_MAX_WORDS, Engine, Transcriber, TranscriberFactory, Transcription,
};
