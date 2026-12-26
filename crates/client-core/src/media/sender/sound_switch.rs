//! What the viewers of my share hear: its sound, or silence for as long as the
//! sound of the computer holds what is not mine to send (F533, T213).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Sound that goes out with my share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SharedSound {
    /// The one its source captures.
    #[default]
    Captured,
    /// Silence in its place: the share and its track go on.
    Silence,
}

/// Set by the engine, read by the sound thread at each frame, without a lock.
#[derive(Debug, Clone, Default)]
pub(crate) struct SoundSwitch(Arc<AtomicBool>);

impl SoundSwitch {
    pub(crate) fn set(&self, sound: SharedSound) {
        self.0
            .store(sound == SharedSound::Silence, Ordering::Release);
    }

    pub(super) fn sound(&self) -> SharedSound {
        if self.0.load(Ordering::Acquire) {
            SharedSound::Silence
        } else {
            SharedSound::Captured
        }
    }
}
