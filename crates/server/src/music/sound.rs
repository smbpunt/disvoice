//! Sound of the pieces of music, between the session of the program and the
//! voice task, which decides what is read and when.

use std::sync::Arc;

use disvoice_protocol::VideoId;
use disvoice_protocol::companion::{
    BlockLength, CompanionFailure, MusicFrame, MusicFrameIndex, StreamId,
};
use tokio::sync::mpsc;

/// What the voice task asks of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SoundAsk {
    /// Prepares a piece, under a number never given before.
    Open { stream: StreamId, video: VideoId },
    /// Frames of an open piece.
    Read {
        stream: StreamId,
        from: MusicFrameIndex,
        count: BlockLength,
    },
    /// This piece is over for the server.
    Close { stream: StreamId },
}

/// Opus frame of 20 ms and of a size to be relayed (F547): it is only made
/// from a [`MusicFrame`], which checks both. Shared by all its listeners.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Frame(Arc<[u8]>);

impl From<MusicFrame> for Frame {
    fn from(frame: MusicFrame) -> Self {
        Self(frame.into_bytes().into())
    }
}

impl Frame {
    /// Its bytes, not copied.
    pub(crate) fn shared(&self) -> Arc<[u8]> {
        Arc::clone(&self.0)
    }
}

/// What happens to a piece that is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StreamEvent {
    /// Consecutive frames, among those asked for.
    Frames { from: u32, frames: Vec<Frame> },
    /// Its number of frames.
    End { frames: u32 },
    /// Nothing more comes.
    Failed(CompanionFailure),
}

/// What the voice task learns of the program.
#[derive(Debug)]
pub(crate) enum SoundEvent {
    /// There is one, asked through this queue, and every piece is to be opened
    /// again there; or there is none any more. Unbounded: the voice task never
    /// waits, and asks for ten seconds of each piece at most.
    Program(Option<mpsc::UnboundedSender<SoundAsk>>),
    /// Of a piece.
    Stream(StreamId, StreamEvent),
}

/// Way of the sound to the voice task. Unbounded: only what it asked for goes
/// through.
pub(super) type SoundOutlet = mpsc::UnboundedSender<SoundEvent>;

/// Its other end, for the voice task.
pub(crate) type SoundInbox = mpsc::UnboundedReceiver<SoundEvent>;
