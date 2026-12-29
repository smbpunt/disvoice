//! What plays in one channel, pure logic: the current piece, its frame at
//! each beat, and the next piece prepared before the end (F544). The time is
//! given by the caller, the program is asked through the `Desk`.

use std::time::Duration;

use disvoice_protocol::companion::StreamId;

use super::cue::{Cue, CueId, Motion, PATIENCE, Sounded};
use super::desk::Desk;
use super::grid::{Grid, position_of, rank_at};
use super::sound::{Sound, Source};
use crate::music::sound::Frame;

/// Frames left when the next piece is prepared: thirty seconds.
const PREPARED: u32 = 30 * 50;

/// A frame to send now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Beat {
    /// When it was due.
    pub(crate) at: Duration,
    /// At 48 kHz; it follows the real time of the channel.
    pub(crate) rtp_time: u64,
    pub(crate) frame: Frame,
}

/// What the channel does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Nothing until the next order.
    Silent,
    /// Waits for enough frames.
    Filling,
    /// Starts at the next beat.
    Ready,
    /// A frame at each beat.
    Flowing,
}

/// Something to tell the playback task, and when it happened.
pub(super) type Told = (CueId, Duration, Sounded);

/// Music of a channel, from its first piece to its last.
#[derive(Debug)]
pub(super) struct Player {
    grid: Grid,
    cue: Cue,
    phase: Phase,
    /// Next frame to hear.
    rank: u32,
    current: Sound,
    /// Piece prepared: opened before its turn.
    next: Option<Sound>,
    /// When the last one was: the queue may change ten times meanwhile.
    prepared: Option<Duration>,
}

impl Player {
    pub(super) fn starting(cue: Cue, now: Duration, desk: &mut Desk) -> Self {
        let mut player = Self {
            grid: Grid::starting(now),
            phase: Phase::Silent,
            rank: 0,
            current: Sound::new(cue.piece.clone()),
            next: None,
            prepared: None,
            cue: cue.clone(),
        };
        player.start(&cue, now, desk);
        player
    }

    /// Follows a new order. The same take only says what comes next.
    pub(super) fn follow(&mut self, cue: Cue, now: Duration, desk: &mut Desk) {
        if let Some(next) = self.next.take() {
            if next.piece == cue.piece && self.current.piece != cue.piece {
                // Its turn, and it is ready.
                std::mem::replace(&mut self.current, next).close(desk);
            } else if cue.next.as_ref() == Some(&next.piece) {
                self.next = Some(next);
            } else {
                next.close(desk);
            }
        }
        if self.current.piece != cue.piece {
            let sound = Sound::new(cue.piece.clone());
            std::mem::replace(&mut self.current, sound).close(desk);
        }
        let same = self.cue.id() == cue.id();
        if !same {
            self.start(&cue, now, desk);
        }
        self.cue = cue;
    }

    /// Goes where a new take starts; a sound that failed is tried again.
    fn start(&mut self, cue: &Cue, now: Duration, desk: &mut Desk) {
        self.rank = rank_at(cue.position);
        self.current.retry(self.rank);
        self.current.go_to(self.rank, desk);
        self.phase = match cue.motion {
            Motion::Play => Phase::Filling,
            Motion::Hold => Phase::Silent,
        };
        self.ask(cue.opens_at, now, desk);
    }

    /// Asks for the sound of what is to be heard, once it can be opened. What
    /// is already heard is asked again even while YouTube refuses the address
    /// of the program, which may have it.
    fn ask(&mut self, opens_at: Duration, now: Duration, desk: &mut Desk) {
        let opened = self.current.source != Source::Closed;
        let hopeless = self.phase == Phase::Filling && self.is_cut(now, desk);
        if self.phase != Phase::Silent && !hopeless && (opened || opens_at <= now) {
            self.current.ask(self.rank, desk);
        }
    }

    /// Is there nothing to hear, nor any way to get it for now?
    fn is_cut(&self, now: Duration, desk: &Desk) -> bool {
        let lost = self.current.source == Source::Closed && !self.current.is_settled(self.rank);
        lost && !desk.finds(now)
    }

    /// Another program, or none: what is there goes on, the rest is asked
    /// again where it was. While nothing plays, the next piece is only asked
    /// for again once the music goes on (`prepare`).
    pub(super) fn reconnect(&mut self, now: Duration, desk: &mut Desk) {
        self.current.lose(self.rank);
        self.ask(self.cue.opens_at, now, desk);
        if let Some(next) = &mut self.next {
            next.lose(0);
            match self.phase {
                Phase::Ready | Phase::Flowing => next.ask(0, desk),
                Phase::Silent | Phase::Filling => {}
            }
        }
    }

    /// The sound that comes from there, if it is one of its own.
    pub(super) fn sound(&mut self, stream: StreamId) -> Option<&mut Sound> {
        let sounds = std::iter::once(&mut self.current).chain(&mut self.next);
        sounds.into_iter().find(|sound| sound.is_from(stream))
    }

    /// Ends the music of the channel.
    pub(super) fn end(self, desk: &Desk) {
        self.current.close(desk);
        if let Some(next) = self.next {
            next.close(desk);
        }
    }

    /// When there is something to do, unless something happens before.
    pub(super) fn deadline(&self, desk: &Desk) -> Option<Duration> {
        match self.phase {
            Phase::Silent => None,
            Phase::Ready | Phase::Flowing => Some(self.grid.at()),
            Phase::Filling if self.current.is_settled(self.rank) => Some(self.grid.at()),
            Phase::Filling => {
                let to_open = self.current.source == Source::Closed && desk.is_connected();
                to_open.then_some(self.cue.opens_at)
            }
        }
    }

    /// Next frame due at `now`; to be called until there is none.
    pub(super) fn beat(
        &mut self,
        now: Duration,
        desk: &mut Desk,
        told: &mut Vec<Told>,
    ) -> Option<Beat> {
        if self.phase == Phase::Filling {
            if self.is_cut(now, desk) {
                self.phase = Phase::Silent;
                told.push((self.cue.id(), now, Sounded::Cut));
                return None;
            }
            self.ask(self.cue.opens_at, now, desk);
            if !self.current.is_settled(self.rank) {
                return None;
            }
            // Once: the beat is chosen here, and the wake-up comes after it.
            self.grid.align(now);
            self.phase = Phase::Ready;
        }
        if self.phase == Phase::Silent || self.grid.at() > now {
            return None;
        }
        self.leave_late(now, desk);
        let at = self.grid.at();
        let Some(frame) = self.current.advance.frame(self.rank).cloned() else {
            self.stall(at, desk, told);
            return None;
        };
        if self.phase == Phase::Ready {
            self.phase = Phase::Flowing;
            let position = position_of(self.rank);
            told.push((self.cue.id(), at, Sounded::Started { position }));
        }
        let beat = Beat {
            at,
            rtp_time: self.grid.rtp_time(),
            frame,
        };
        self.step(at, desk, told);
        Some(beat)
    }

    /// The music does not slow down with the server: what could not be sent in
    /// time is not heard.
    fn leave_late(&mut self, now: Duration, desk: &mut Desk) {
        let left = self.grid.leave_late(now);
        if left > 0 {
            let left = u32::try_from(left).unwrap_or(u32::MAX);
            self.rank = self.rank.saturating_add(left);
            self.current.go_to(self.rank, desk);
        }
    }

    /// The frame of this beat is not there: the piece is over, broken, or late.
    fn stall(&mut self, at: Duration, desk: &mut Desk, told: &mut Vec<Told>) {
        let (phase, what) = if self.current.advance.is_over(self.rank) {
            (Phase::Silent, Sounded::Over)
        } else if let Source::Failed(reason) = self.current.source {
            (Phase::Silent, Sounded::Failed(reason))
        } else if self.is_cut(at, desk) {
            (Phase::Silent, Sounded::Cut)
        } else {
            (Phase::Filling, Sounded::Dry)
        };
        self.phase = phase;
        told.push((self.cue.id(), at, what));
        self.ask(self.cue.opens_at, at, desk);
    }

    /// The frame of this beat is on its way: gets the following ones ready.
    fn step(&mut self, at: Duration, desk: &mut Desk, told: &mut Vec<Told>) {
        self.grid.step();
        self.rank += 1;
        self.current.advance.heard(self.rank);
        self.ask(self.cue.opens_at, at, desk);
        if self.current.advance.is_over(self.rank) {
            // Told at once: the next piece can take the very next beat.
            self.phase = Phase::Silent;
            told.push((self.cue.id(), at, Sounded::Over));
        }
        self.prepare(at, desk);
    }

    /// Opens the next piece when the current one is almost over: a prepared
    /// one follows without a silence. One lost while nothing played is asked for
    /// again.
    fn prepare(&mut self, at: Duration, desk: &mut Desk) {
        if let Some(next) = &mut self.next
            && next.source == Source::Closed
        {
            next.ask(0, desk);
        }
        let (None, Some(piece)) = (&self.next, &self.cue.next) else {
            return;
        };
        if self.prepared.is_some_and(|last| at < last + PATIENCE) {
            return;
        }
        let end = self.current.advance.end();
        let end = end.or_else(|| self.cue.length.map(rank_at));
        if end.is_some_and(|end| self.rank.saturating_add(PREPARED) >= end) {
            let mut next = Sound::new(piece.clone());
            next.ask(0, desk);
            self.next = Some(next);
            self.prepared = Some(at);
        }
    }
}

#[cfg(test)]
mod tests;
