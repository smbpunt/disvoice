//! The sound of the music (F544): what the voice task is ordered to play, and
//! what it says of it. The order follows from the state of the queue, and the
//! clock of the piece from what is really heard.

use std::time::Duration;

use disvoice_protocol::companion::CompanionFailure;
use disvoice_protocol::{PlaybackMedia, PlaybackOutcome, PlaybackState};

use super::{Held, Outcome, Queue, changed};
use crate::music::sound::Supply;
use crate::playback::entry::{Entry, Heard, Hold};
use crate::voice::{Cue, CueId, Motion, PATIENCE, Piece, Sounded};

/// Failures in a row that say nothing of the pieces, after which the queue
/// stops rather than empty itself (F544).
const MOST_FAILURES: u32 = 3;

/// When the next piece may be asked of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Opening {
    /// The one before was heard to its end.
    AtOnce,
    /// It was skipped, by a jump to its end too, removed or given up.
    Later,
}

impl Opening {
    pub(super) fn at(self, now: Duration) -> Duration {
        match self {
            Opening::AtOnce => now,
            Opening::Later => now + PATIENCE,
        }
    }
}

fn piece(entry: &Entry, attempt: u32) -> Piece {
    Piece {
        entry: entry.shown.entry_id,
        video: entry.shown.video_id.clone(),
        attempt,
    }
}

impl Queue {
    /// What the voice task is to play; `None`: videos are not its business.
    pub(in crate::playback) fn cue(&self) -> Option<Cue> {
        let current = &self.current;
        match current.media {
            PlaybackMedia::Video => return None,
            PlaybackMedia::Music => {}
        }
        let motion = match (current.hold, self.empty_since) {
            (Hold::Running, None) => Motion::Play,
            (Hold::Running, Some(_)) | (Hold::Paused | Hold::Held(_), _) => Motion::Hold,
        };
        Some(Cue {
            piece: piece(&current.entry, current.sound.attempt),
            take: current.sound.take,
            motion,
            position: current.sound.from,
            opens_at: current.sound.opens_at,
            length: current
                .length()
                .map(|length| Duration::from_millis(length.get())),
            next: self.waiting.iter().next().map(|entry| piece(entry, 0)),
        })
    }

    /// The voice task says what happens to the order `id`, the program giving
    /// `supply`; nothing changes if it is no longer the last one.
    pub(in crate::playback) fn sounded(
        &mut self,
        id: CueId,
        (what, at): (Sounded, Duration),
        supply: Supply,
    ) -> Outcome {
        if self.cue().map(|cue| cue.id()) != Some(id) {
            return Outcome::Unchanged;
        }
        match what {
            Sounded::Started { position } => {
                self.failures = 0;
                self.current.sound.heard = Heard::Flowing;
                self.current.clock.go_to(position, at);
                self.settle(at);
                Outcome::Current
            }
            Sounded::Dry => {
                self.current.sound.heard = Heard::Awaited;
                changed(self.settle(at), Outcome::Current)
            }
            Sounded::Cut => self.hold_back(Held::cut(supply, at), at),
            Sounded::Over if self.is_empty_piece(at) => self.fail_again(at, supply),
            Sounded::Over => self.next(at, Opening::AtOnce),
            Sounded::Failed(reason) => self.fail(reason, at, supply),
        }
    }

    /// Is it over without a single frame?
    fn is_empty_piece(&self, at: Duration) -> bool {
        self.sound_awaited() && self.current.clock.position(at).is_zero()
    }

    /// The program cannot give the sound of the current piece. While YouTube
    /// refuses its address, none of the others would do better: the piece
    /// keeps its place until someone resumes it. The refusal may be over
    /// already: what the program gives now says it, not this one.
    fn fail(&mut self, reason: CompanionFailure, at: Duration, supply: Supply) -> Outcome {
        match reason {
            CompanionFailure::AddressRefused { .. } => self.hold_after_failure(at, supply),
            CompanionFailure::NotFound
            | CompanionFailure::NotPlayable
            | CompanionFailure::Live
            | CompanionFailure::AdultsOnly
            | CompanionFailure::TooLong => self.give_up(at),
            // Three videos in a row without a sound: the program no longer
            // finds it.
            CompanionFailure::UnsupportedAudio
            | CompanionFailure::YoutubeUnavailable
            | CompanionFailure::Internal => self.fail_again(at, supply),
        }
    }

    /// The current piece failed for a reason that is not its own: it is
    /// skipped, but not after others that did too. The next ones would do no
    /// better, and it keeps its place (F544).
    pub(super) fn fail_again(&mut self, at: Duration, supply: Supply) -> Outcome {
        self.failures = self.failures.saturating_add(1);
        if self.failures < MOST_FAILURES {
            self.give_up(at)
        } else {
            self.hold_after_failure(at, supply)
        }
    }

    /// Whoever resumes it has it opened again, but not at once: a program that
    /// never answered, or had no sound, is not waited for on the same stream.
    fn hold_after_failure(&mut self, at: Duration, supply: Supply) -> Outcome {
        let sound = &mut self.current.sound;
        sound.attempt = sound.attempt.saturating_add(1);
        sound.opens_at = Opening::Later.at(at);
        self.hold_back(Held::waiting(supply, at), at)
    }

    /// Goes on without the current piece; its note says so if it was never
    /// heard.
    pub(super) fn give_up(&mut self, at: Duration) -> Outcome {
        self.given_up = self.current.refusal_note(PlaybackOutcome::Failed);
        self.next(at, Opening::Later)
    }

    /// Is the current entry a piece of music that loads?
    pub(super) fn sound_awaited(&self) -> bool {
        match self.current.media {
            PlaybackMedia::Music => self.current.clock.state() == PlaybackState::Loading,
            PlaybackMedia::Video => false,
        }
    }
}
