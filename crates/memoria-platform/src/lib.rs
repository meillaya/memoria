//! Platform-neutral process plumbing: paths, single-instance lock, Unix-socket
//! IPC. OS-specific capture/injection/hotkey code lives in other crates.
#![deny(unsafe_op_in_unsafe_fn)]

pub mod ipc;
pub mod lock;
pub mod paths;

pub use paths::Paths;
pub mod time;
