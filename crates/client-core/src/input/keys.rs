//! State of the keys that open the microphone, shared between the system
//! listener, which writes it, and the audio processing thread, which reads
//! it at each step: plain atomics, with no lock or allocation.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::InputEvent;
use crate::cut::CutRequests;

/// Position of a key as read by the processing thread.
#[cfg_attr(not(feature = "audio"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyPosition {
    Up,
    Down,
}

/// State of a tracked key, shared by its clones.
#[derive(Debug, Clone, Default)]
pub struct KeyState {
    down: Arc<AtomicBool>,
}

impl KeyState {
    /// New state, key released.
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes a press or a release into account.
    pub fn apply(&self, event: InputEvent) {
        let down = match event {
            InputEvent::Pressed => true,
            InputEvent::Released => false,
        };
        self.down.store(down, Ordering::Release);
    }

    /// Is the key pressed? Read for the system listeners
    /// (their safeguard and their tests); audio reads the position.
    pub fn is_down(&self) -> bool {
        self.down.load(Ordering::Acquire)
    }

    #[cfg_attr(not(feature = "audio"), allow(dead_code))]
    pub(crate) fn position(&self) -> KeyPosition {
        if self.is_down() {
            KeyPosition::Down
        } else {
            KeyPosition::Up
        }
    }
}

/// What the microphone gate reads outside the application engine: the two
/// keys that open it, and its cuts announced but not yet applied (F447).
#[derive(Debug, Clone, Default)]
pub struct MicKeys {
    /// Push-to-talk key (F102).
    pub push_to_talk: KeyState,
    /// Priority speaker key (F430).
    pub priority_speaker: KeyState,
    cuts: CutRequests,
}

impl MicKeys {
    /// Keys released, no cut announced.
    pub fn new() -> Self {
        Self::default()
    }

    /// Keys released, with the announced cuts of `cuts`.
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    pub(crate) fn with_cuts(cuts: CutRequests) -> Self {
        Self {
            cuts,
            ..Self::default()
        }
    }

    /// Announced cuts of the microphone, read by its gate.
    pub(crate) fn cuts(&self) -> &CutRequests {
        &self.cuts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_state_follows_the_events() {
        let key = KeyState::new();
        assert_eq!(key.position(), KeyPosition::Up);
        let shared = key.clone();
        shared.apply(InputEvent::Pressed);
        shared.apply(InputEvent::Pressed);
        assert_eq!(key.position(), KeyPosition::Down);
        assert!(key.is_down());
        shared.apply(InputEvent::Released);
        assert_eq!(key.position(), KeyPosition::Up);
        assert!(!key.is_down());
    }

    #[test]
    fn the_two_keys_are_apart() {
        let keys = MicKeys::new();
        keys.clone().priority_speaker.apply(InputEvent::Pressed);
        assert!(keys.priority_speaker.is_down());
        assert!(!keys.push_to_talk.is_down());
    }
}
