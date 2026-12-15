//! Memoria core: pure domain logic with no platform or I/O dependencies beyond
//! reading config/model files. Every module here is unit-tested and safe to use
//! from both the app and the CLI.
#![forbid(unsafe_code)]

pub mod config;
pub mod error;
pub mod ipc;
pub mod models;
pub mod rules;
pub mod state;
pub mod vad;

pub use error::{MemoriaError, Result};
