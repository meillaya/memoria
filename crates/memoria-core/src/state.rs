//! Dictation lifecycle states and window references (pure types).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Idle,
    Arming,
    Recording,
    Stopping,
    Transcribing,
    Cleaning,
    Inserting,
    Error,
}

impl Phase {
    /// Legal transitions in the dictation state machine.
    pub fn can_transition(self, to: Phase) -> bool {
        use Phase::*;
        matches!(
            (self, to),
            (Idle, Arming)
                | (Arming, Recording)
                | (Arming, Idle)
                | (Recording, Stopping)
                | (Recording, Idle)
                | (Stopping, Transcribing)
                | (Stopping, Idle)
                | (Transcribing, Cleaning)
                | (Transcribing, Idle)
                | (Cleaning, Inserting)
                | (Cleaning, Idle)
                | (Inserting, Idle)
                | (Idle, Error)
                | (Arming, Error)
                | (Recording, Error)
                | (Stopping, Error)
                | (Transcribing, Error)
                | (Cleaning, Error)
                | (Inserting, Error)
                | (Error, Idle)
                | (Error, Arming)
        )
    }

    pub fn is_busy(self) -> bool {
        !matches!(self, Phase::Idle | Phase::Error)
    }
}

/// A window focused at recording start; used by the focus guard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WindowRef {
    pub app_id: Option<String>,
    pub bundle_id: Option<String>,
    pub title: Option<String>,
    pub window_id: Option<u64>,
    pub pid: Option<u32>,
}

impl WindowRef {
    pub fn is_available(&self) -> bool {
        self.app_id.is_some() || self.bundle_id.is_some()
    }

    /// True when `self` and `other` definitely refer to the same window.
    pub fn same_window(&self, other: &WindowRef) -> bool {
        if let (Some(a), Some(b)) = (self.window_id, other.window_id) {
            return a == b;
        }
        if let (Some(a), Some(b)) = (self.app_id.as_deref(), other.app_id.as_deref()) {
            return a == b;
        }
        if let (Some(a), Some(b)) = (self.bundle_id.as_deref(), other.bundle_id.as_deref()) {
            return a == b;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_transitions_are_legal() {
        let path = [
            Phase::Idle,
            Phase::Arming,
            Phase::Recording,
            Phase::Stopping,
            Phase::Transcribing,
            Phase::Cleaning,
            Phase::Inserting,
            Phase::Idle,
        ];
        for w in path.windows(2) {
            assert!(w[0].can_transition(w[1]), "{:?} -> {:?}", w[0], w[1]);
        }
    }

    #[test]
    fn illegal_transitions_are_rejected() {
        assert!(!Phase::Idle.can_transition(Phase::Recording));
        assert!(!Phase::Recording.can_transition(Phase::Inserting));
        assert!(!Phase::Transcribing.can_transition(Phase::Arming));
        assert!(!Phase::Error.can_transition(Phase::Inserting));
    }

    #[test]
    fn cancel_returns_to_idle_from_any_busy_phase() {
        for p in [
            Phase::Arming,
            Phase::Recording,
            Phase::Stopping,
            Phase::Transcribing,
            Phase::Cleaning,
            Phase::Inserting,
        ] {
            assert!(p.can_transition(Phase::Idle), "{p:?}");
        }
    }

    #[test]
    fn focus_guard_window_comparison() {
        let a = WindowRef {
            app_id: Some("zen".into()),
            window_id: Some(58),
            ..Default::default()
        };
        let b = WindowRef {
            app_id: Some("zen".into()),
            window_id: Some(59),
            ..Default::default()
        };
        assert!(a.same_window(&a.clone()));
        assert!(!a.same_window(&b));
        let c = WindowRef {
            bundle_id: Some("com.apple.Terminal".into()),
            ..Default::default()
        };
        assert!(c.same_window(&c.clone()));
        assert!(c.is_available());
    }
}
