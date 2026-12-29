//! The sound of the music (F544): what the voice task is ordered to play, and
//! what it says of it. The order follows from the state of the queue, and the
//! clock of the piece from what is really heard.

use std::time::Duration;

use disvoice_protocol::companion::CompanionFailure;
use disvoice_protocol::{PlaybackMedia, PlaybackOutcome, PlaybackState};

use super::{Outcome, Queue, changed};
use crate::playback::entry::{Entry, Heard, Hold};
use crate::voice::{Cue, CueId, Motion, PATIENCE, Piece, Sounded};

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

fn piece(entry: &Entry) -> Piece {
    Piece {
        entry: entry.shown.entry_id,
        video: entry.shown.video_id.clone(),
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
            (Hold::Running, Some(_)) | (Hold::Paused, _) => Motion::Hold,
        };
        Some(Cue {
            piece: piece(&current.entry),
            take: current.sound.take,
            motion,
            position: current.sound.from,
            opens_at: current.sound.opens_at,
            length: current
                .length()
                .map(|length| Duration::from_millis(length.get())),
            next: self.waiting.iter().next().map(piece),
        })
    }

    /// The voice task says what happens to the order `id`; nothing changes if
    /// it is no longer the last one.
    pub(in crate::playback) fn sounded(
        &mut self,
        id: CueId,
        what: Sounded,
        at: Duration,
    ) -> Outcome {
        if self.cue().map(|cue| cue.id()) != Some(id) {
            return Outcome::Unchanged;
        }
        match what {
            Sounded::Started { position } => {
                self.current.sound.heard = Heard::Flowing;
                self.current.clock.go_to(position, at);
                self.settle(at);
                Outcome::Current
            }
            Sounded::Dry => {
                self.current.sound.heard = Heard::Awaited;
                changed(self.settle(at), Outcome::Current)
            }
            Sounded::Over if self.is_empty_piece(at) => self.give_up(at),
            Sounded::Over => self.next(at, Opening::AtOnce),
            Sounded::Failed(reason) => self.fail(reason, at),
        }
    }

    /// Is it over without a single frame?
    fn is_empty_piece(&self, at: Duration) -> bool {
        self.sound_awaited() && self.current.clock.position(at).is_zero()
    }

    /// The program cannot give the sound of the current piece. While YouTube
    /// refuses its address, none of the others would do better: the queue
    /// waits, paused where it was, and whoever resumes it tries again. Any
    /// other reason is about this piece, which is skipped.
    fn fail(&mut self, reason: CompanionFailure, at: Duration) -> Outcome {
        match reason {
            CompanionFailure::AddressRefused { .. } => {
                self.current.hold = Hold::Paused;
                self.current.restart(at);
                self.settle(at);
                Outcome::Current
            }
            CompanionFailure::NotFound
            | CompanionFailure::NotPlayable
            | CompanionFailure::Live
            | CompanionFailure::AdultsOnly
            | CompanionFailure::TooLong
            | CompanionFailure::UnsupportedAudio
            | CompanionFailure::YoutubeUnavailable
            | CompanionFailure::Internal => self.give_up(at),
        }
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
