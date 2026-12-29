//! What the playback task orders to play, and what it is told of it. It
//! decides alone of what plays (F544); the voice task plays it, and says when
//! it is really heard.

use std::time::Duration;

use disvoice_protocol::companion::CompanionFailure;
use disvoice_protocol::{ChannelId, PlaybackEntryId, VideoId};

/// Shortest time between two pieces asked of the program that are not heard to
/// their end: neither someone who skips or moves ten of them nor a broken
/// playlist asks YouTube for each.
pub(crate) const PATIENCE: Duration = Duration::from_secs(1);

/// Entry of a queue, and the video whose sound it is. Another attempt is
/// another piece: nothing that came of the one before is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Piece {
    pub(crate) entry: PlaybackEntryId,
    pub(crate) video: VideoId,
    /// How many times it failed and kept its place.
    pub(crate) attempt: u32,
}

/// Does the piece advance?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Motion {
    Play,
    /// Paused, or nobody is there to listen.
    Hold,
}

/// An order on a piece: each jump, pause or resumption is a new take. What is
/// told of an older one is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CueId {
    pub(crate) entry: PlaybackEntryId,
    pub(crate) take: u64,
}

/// What the music of a channel does, until the next order. The times are those
/// of `crate::clock::Timer`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cue {
    pub(crate) piece: Piece,
    pub(crate) take: u64,
    pub(crate) motion: Motion,
    /// Where it starts in the piece.
    pub(crate) position: Duration,
    /// The piece is not asked of the program before, unless it was prepared.
    pub(crate) opens_at: Duration,
    /// Length of the piece, as it is shown: it only says when to prepare the
    /// next one. The program says where it ends.
    pub(crate) length: Option<Duration>,
    /// Piece that comes after it, so far.
    pub(crate) next: Option<Piece>,
}

impl Cue {
    pub(crate) fn id(&self) -> CueId {
        CueId {
            entry: self.piece.entry,
            take: self.take,
        }
    }
}

/// What happens to an order to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sounded {
    /// It is heard, from this position on.
    Started { position: Duration },
    /// The sound does not come fast enough: it will start again by itself.
    Dry,
    /// Nothing is left to hear, and the program cannot give more for now: it
    /// is away, or YouTube refuses its address (F549, F564). Silent until the
    /// next order.
    Cut,
    /// The last frame left.
    Over,
    /// Its sound does not come any more, and all that did was played.
    Failed(CompanionFailure),
}

/// What the playback task is told of the music of a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SoundReport {
    pub(crate) channel: ChannelId,
    pub(crate) id: CueId,
    /// When it happened.
    pub(crate) at: Duration,
    pub(crate) what: Sounded,
}
