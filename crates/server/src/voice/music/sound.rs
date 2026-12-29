//! Sound of one piece, pure logic: where it comes from, and its frames in
//! advance.

use disvoice_protocol::companion::{CompanionFailure, StreamId};

use super::advance::Advance;
use super::cue::Piece;
use super::desk::Desk;
use crate::music::sound::StreamEvent;

/// Frames asked for and not received beyond which a jump opens the piece again:
/// the program keeps 128 reads, of a second, and each jump adds ten at most.
const MOST_AWAITED: u32 = 100 * 50;

/// Where the sound of a piece comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    /// Not asked for yet, or lost with its program.
    Closed,
    Open(StreamId),
    /// The program gave it up.
    Failed(CompanionFailure),
}

/// Sound of a piece.
#[derive(Debug)]
pub(super) struct Sound {
    pub(super) piece: Piece,
    pub(super) source: Source,
    pub(super) advance: Advance,
    /// Frames asked for since it was opened, and not received.
    awaited: u32,
}

impl Sound {
    pub(super) fn new(piece: Piece) -> Self {
        Self {
            piece,
            source: Source::Closed,
            advance: Advance::starting(0),
            awaited: 0,
        }
    }

    /// Opens it if it is not, and asks what there is to hear from this rank on.
    pub(super) fn ask(&mut self, heard: u32, desk: &mut Desk) {
        if self.source == Source::Closed
            && let Some(stream) = desk.open(&self.piece.video)
        {
            self.source = Source::Open(stream);
            self.awaited = 0;
        }
        if let Source::Open(stream) = self.source {
            while let Some((from, count)) = self.advance.next_read(heard) {
                desk.read(stream, from, count);
                self.awaited += count;
            }
        }
    }

    /// Goes to this rank.
    pub(super) fn go_to(&mut self, rank: u32, desk: &mut Desk) {
        self.advance.go_to(rank);
        let Source::Open(old) = self.source else {
            return;
        };
        if self.awaited < MOST_AWAITED {
            return;
        }
        // The new one first: the program thus keeps the sound of the piece.
        if let Some(new) = desk.open(&self.piece.video) {
            desk.close(old);
            self.source = Source::Open(new);
            self.awaited = 0;
            self.advance.lose_missing(rank);
        }
    }

    /// The program that was asked is gone.
    pub(super) fn lose(&mut self, heard: u32) {
        if let Source::Open(_) = self.source {
            self.source = Source::Closed;
            self.advance.lose_missing(heard);
        }
    }

    pub(super) fn close(self, desk: &Desk) {
        if let Source::Open(stream) = self.source {
            desk.close(stream);
        }
    }

    /// Is this one its own?
    pub(super) fn is_from(&self, stream: StreamId) -> bool {
        self.source == Source::Open(stream)
    }

    /// Takes what happens to it.
    pub(super) fn hear(&mut self, event: StreamEvent) {
        match event {
            StreamEvent::Frames { from, frames } => {
                self.awaited = self.awaited.saturating_sub(frames.len() as u32);
                self.advance.receive(from, frames);
            }
            StreamEvent::End { frames } => {
                // The whole piece is there: every read is answered at once.
                self.awaited = 0;
                self.advance.ends(frames);
            }
            StreamEvent::Failed(reason) => self.source = Source::Failed(reason),
        }
    }

    /// A sound that failed is tried again; what came of it stays.
    pub(super) fn retry(&mut self, heard: u32) {
        if let Source::Failed(_) = self.source {
            self.source = Source::Closed;
            self.advance.lose_missing(heard);
        }
    }

    /// Is everything there to start from this rank, for better or worse?
    pub(super) fn is_settled(&self, rank: u32) -> bool {
        matches!(self.source, Source::Failed(_)) || self.advance.is_ready(rank)
    }
}
