//! Sound of the pieces of music, between the session of the program and the
//! voice task, which decides what is read and when.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::companion::{
    BlockLength, CompanionFailure, MusicFrame, MusicFrameIndex, StreamId,
};
use disvoice_protocol::{MAX_YOUTUBE_WAIT_MS, RetryDelay, VideoId};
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

/// What the program can give for now (F549, F564). The times are those of
/// `crate::clock::Timer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Supply {
    /// Nothing: there is no program, since then.
    Absent { since: Duration },
    /// Everything; but only what it already has until `refused_until`, when
    /// YouTube refuses its address.
    There { refused_until: Option<Duration> },
}

impl Default for Supply {
    /// As the server starts.
    fn default() -> Self {
        Self::Absent {
            since: Duration::ZERO,
        }
    }
}

impl Supply {
    /// End of the refusal in progress at this time, if there is one.
    pub(crate) fn refused_until(self, at: Duration) -> Option<Duration> {
        match self {
            Supply::Absent { .. } => None,
            Supply::There { refused_until } => refused_until.filter(|until| *until > at),
        }
    }
}

/// What is left at `now` of a wait that ends at `until`, as it is told.
pub(crate) fn wait_left(until: Duration, now: Duration) -> RetryDelay {
    let left = until.saturating_sub(now).as_nanos().div_ceil(1_000_000);
    let left = u64::try_from(left).unwrap_or(MAX_YOUTUBE_WAIT_MS);
    RetryDelay::new(left.clamp(1, MAX_YOUTUBE_WAIT_MS)).expect("cut to the bounds of the type")
}

/// What the voice task learns of the program.
#[derive(Debug)]
pub(crate) enum SoundEvent {
    /// There is one, and every piece is to be opened again there.
    Arrived {
        /// Way to ask it. Unbounded: the voice task never waits, and asks for
        /// ten seconds of each piece at most.
        line: mpsc::UnboundedSender<SoundAsk>,
        /// End of the refusal of YouTube that it is waiting for.
        refused_until: Option<Duration>,
    },
    /// There is none any more, since then.
    Left { at: Duration },
    /// YouTube refuses its address until then, or no longer does.
    Refused { until: Option<Duration> },
    /// Of a piece.
    Stream(StreamId, StreamEvent),
}

/// Way of the sound to the voice task. Unbounded: only what it asked for goes
/// through.
pub(super) type SoundOutlet = mpsc::UnboundedSender<SoundEvent>;

/// Its other end, for the voice task.
pub(crate) type SoundInbox = mpsc::UnboundedReceiver<SoundEvent>;
