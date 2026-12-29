//! Music held back (F549, F564): the only state machine of what stops a piece
//! without anyone asking for it, apart from the pause of a person. It follows
//! from what the music program can give, whatever the piece.

use std::time::Duration;

use disvoice_protocol::PlaybackHold;

use super::{Outcome, Queue};
use crate::music::sound::{Supply, wait_left};
use crate::playback::entry::Hold;

/// A program back before this goes on by itself with what its loss stopped.
const SHORT_LOSS: Duration = Duration::from_secs(60);

/// Why the current piece is held back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::playback) enum Held {
    /// YouTube refuses the address of the program until then.
    Refused { until: Duration },
    /// The program is away. Back before `resumes_before`, the music goes on by
    /// itself; `None`: someone has to resume it.
    Lost { resumes_before: Option<Duration> },
    /// Nothing prevents it any more: someone has to resume it.
    Ready,
}

impl Held {
    /// A piece whose sound does not come at `at`, the program giving nothing.
    pub(super) fn cut(supply: Supply, at: Duration) -> Self {
        match supply {
            Supply::Absent { since } => Held::Lost {
                resumes_before: Some(since + SHORT_LOSS),
            },
            Supply::There { .. } => Self::waiting(supply, at),
        }
    }

    /// A piece that someone will have to resume.
    pub(super) fn waiting(supply: Supply, at: Duration) -> Self {
        match (supply, supply.refused_until(at)) {
            (Supply::Absent { .. }, _) => Held::Lost {
                resumes_before: None,
            },
            (Supply::There { .. }, Some(until)) => Held::Refused { until },
            (Supply::There { .. }, None) => Held::Ready,
        }
    }

    /// What becomes of it once the program gives this; `None`: the music goes
    /// on by itself.
    fn after(self, supply: Supply, at: Duration) -> Option<Self> {
        match (self, supply) {
            (Held::Lost { .. }, Supply::Absent { .. }) => Some(self),
            (
                Held::Lost {
                    resumes_before: Some(limit),
                },
                Supply::There { .. },
            ) if at < limit && supply.refused_until(at).is_none() => None,
            (Held::Refused { .. } | Held::Lost { .. } | Held::Ready, _) => {
                Some(Self::waiting(supply, at))
            }
        }
    }

    /// As it is told at `now`.
    pub(super) fn told(self, now: Duration) -> PlaybackHold {
        match self {
            Held::Refused { until } => PlaybackHold::Refused {
                retry_in_ms: wait_left(until, now),
            },
            Held::Lost { .. } => PlaybackHold::Lost,
            Held::Ready => PlaybackHold::Ready,
        }
    }
}

impl Queue {
    /// Holds the current piece back where it is.
    pub(super) fn hold_back(&mut self, held: Held, at: Duration) -> Outcome {
        self.current.hold = Hold::Held(held);
        self.current.restart(at);
        self.settle(at);
        Outcome::Current
    }

    /// The music program gives this from now on. Only what is held back
    /// changes: the rest plays what it has, and says itself when it runs out.
    pub(in crate::playback) fn supplied(&mut self, supply: Supply, at: Duration) -> Outcome {
        let Hold::Held(held) = self.current.hold else {
            return Outcome::Unchanged;
        };
        match held.after(supply, at) {
            Some(same) if same == held => return Outcome::Unchanged,
            Some(held) => self.current.hold = Hold::Held(held),
            None => {
                self.current.hold = Hold::Running;
                self.current.restart(at);
                self.settle(at);
            }
        }
        Outcome::Current
    }
}
