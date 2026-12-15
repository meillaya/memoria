//! macOS insertion backend: not implemented in this revision.
//!
//! The planned implementation is CGEvent Unicode typing, NSPasteboard/Cmd+V
//! paste, NSWorkspace frontmost-app focus checks and secure-input detection.
//! Until then, macOS builds fail loudly at injection time instead of typing
//! into the wrong place.

use memoria_core::config::InsertionConfig;
use memoria_core::state::WindowRef;

use crate::{FocusInfo, InsertionPlan};

const UNIMPLEMENTED: &str = "macOS insertion is not implemented in this build";

pub fn focused_window() -> FocusInfo {
    FocusInfo {
        available: false,
        window: WindowRef::default(),
        error: Some(UNIMPLEMENTED.into()),
    }
}

pub fn clipboard_set(_text: &str) -> Result<(), String> {
    Err(UNIMPLEMENTED.into())
}

pub fn execute(
    _text: &str,
    _cfg: &InsertionConfig,
    _plan: &InsertionPlan,
) -> Result<(String, String), String> {
    Err(UNIMPLEMENTED.into())
}
