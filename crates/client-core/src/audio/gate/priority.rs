//! Priority speaker key, as the microphone gate sees it (F430, F431): its
//! position, its 200 ms hold, my right on the voice's server, and what is to
//! be asked of this server. Pure state: [`super::MicGate`] alone decides
//! whether the microphone opens.

use super::{AnnouncedCut, RELEASE_BLOCKS};
use crate::input::KeyPosition;

/// May I speak with priority on the active voice's server (F429)? Only
/// spares the key from opening the microphone for nothing: the server checks
/// the right itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PriorityRight {
    /// Not an admin there, or outside voice: the key does nothing.
    #[default]
    Denied,
    /// Admin there.
    Granted,
}

/// Is my priority voice going out, opened by the key?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PriorityVoice {
    #[default]
    Off,
    /// `press` numbers the presses: a second one within the hold of the
    /// first is a new request, in case the server ended the first (F441).
    On { press: u64 },
}

/// What becomes of the press in progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Speech {
    /// Has not opened the microphone yet.
    Waiting,
    /// Speaks with priority.
    Speaking,
    /// Interrupted by a cut or the loss of the right: the key may still open
    /// the microphone, but only a new press speaks with priority again.
    Interrupted,
}

/// Priority speaker key.
#[derive(Debug, Clone)]
pub(super) struct PriorityKey {
    right: PriorityRight,
    /// Loss of the right on its way.
    loss: AnnouncedCut,
    position: KeyPosition,
    /// Blocks remaining open after the key is released.
    hold: u32,
    press: u64,
    speech: Speech,
}

impl PriorityKey {
    pub(super) fn new() -> Self {
        Self {
            right: PriorityRight::Denied,
            loss: AnnouncedCut::None,
            position: KeyPosition::Up,
            hold: 0,
            press: 0,
            speech: Speech::Waiting,
        }
    }

    pub(super) fn set_right(&mut self, right: PriorityRight) {
        self.right = right;
    }

    pub(super) fn set_loss(&mut self, loss: AnnouncedCut) {
        self.loss = loss;
    }

    pub(super) fn end_hold(&mut self) {
        self.hold = 0;
    }

    fn allowed(&self) -> bool {
        self.right == PriorityRight::Granted && self.loss == AnnouncedCut::None
    }

    pub(super) fn set_position(&mut self, position: KeyPosition) {
        if (self.position, position) == (KeyPosition::Up, KeyPosition::Down) {
            self.press += 1;
            self.speech = Speech::Waiting;
        }
        self.position = position;
    }

    /// Does the key ask for an open microphone: pressed or within its hold,
    /// with the right to?
    pub(super) fn opens(&self) -> bool {
        self.allowed() && (self.position == KeyPosition::Down || self.hold > 0)
    }

    /// To call after each change of state of the gate; `blocked`: a cut takes
    /// precedence over the key.
    pub(super) fn settle(&mut self, blocked: bool) {
        if blocked || !self.allowed() {
            self.hold = 0;
            if self.speech == Speech::Speaking {
                self.speech = Speech::Interrupted;
            }
        } else if self.speech == Speech::Waiting && self.position == KeyPosition::Down {
            self.speech = Speech::Speaking;
        }
    }

    /// Counts a block of an open microphone.
    pub(super) fn pass_block(&mut self) {
        self.hold = match self.position {
            KeyPosition::Down => RELEASE_BLOCKS,
            KeyPosition::Up => self.hold.saturating_sub(1),
        };
    }

    /// What the server must know of this key; a cut has already interrupted
    /// the speech ([`Self::settle`]).
    pub(super) fn voice(&self) -> PriorityVoice {
        if self.opens() && self.speech == Speech::Speaking {
            PriorityVoice::On { press: self.press }
        } else {
            PriorityVoice::Off
        }
    }
}
