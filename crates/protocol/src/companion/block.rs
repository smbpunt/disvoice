//! Frames of music, the only binary messages: a run of consecutive Opus
//! frames of one piece.
//!
//! | Bytes | Content |
//! | --- | --- |
//! | 0 to 3 | piece of music (`StreamId`), big-endian |
//! | 4 to 7 | rank of the first frame, big-endian |
//! | then, for each frame | length on 2 bytes, big-endian, and its bytes |

use std::time::Duration;

use crate::companion::values::{MusicFrameIndex, StreamId};
use crate::constants::{
    MAX_FRAME_BYTES, MAX_MUSIC_FRAME_BYTES, MAX_MUSIC_FRAMES, MUSIC_BLOCK_FRAMES, MUSIC_FRAME_MS,
};
use crate::types::opus::opus_duration;

/// Bytes before the first frame.
const HEADER_BYTES: usize = 8;

/// Bytes of the length of a frame.
const LENGTH_BYTES: usize = 2;

// The heaviest block fits in a WebSocket frame.
const _: () = assert!(
    HEADER_BYTES + MUSIC_BLOCK_FRAMES * (LENGTH_BYTES + MAX_MUSIC_FRAME_BYTES) <= MAX_FRAME_BYTES
);

/// Refused block or frame of music (F547).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MusicBlockError {
    /// The message stops in the middle of its header or of a frame.
    #[error("truncated block of music")]
    Truncated,
    /// No frame, or more than one second of them.
    #[error("{actual} frames in a block of music, 1 to {MUSIC_BLOCK_FRAMES} expected")]
    FrameCount {
        /// Number received.
        actual: usize,
    },
    /// Empty frame, or too large to be relayed in one packet.
    #[error("frame of music of {actual} bytes, 1 to {MAX_MUSIC_FRAME_BYTES} expected")]
    FrameSize {
        /// Size received.
        actual: usize,
    },
    /// The frame does not last 20 ms, or is not Opus.
    #[error("frame of music that does not last {MUSIC_FRAME_MS} ms")]
    FrameDuration,
    /// Frames beyond the longest piece of music.
    #[error("frame of music beyond the longest piece")]
    TooFar,
}

/// Opus frame of music: 20 ms, 1 to 1,000 bytes. Built only if it can be
/// relayed as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicFrame(Vec<u8>);

impl MusicFrame {
    /// Checks the size and the duration of the frame.
    pub fn new(bytes: Vec<u8>) -> Result<Self, MusicBlockError> {
        if !(1..=MAX_MUSIC_FRAME_BYTES).contains(&bytes.len()) {
            return Err(MusicBlockError::FrameSize {
                actual: bytes.len(),
            });
        }
        if opus_duration(&bytes) != Some(Duration::from_millis(MUSIC_FRAME_MS)) {
            return Err(MusicBlockError::FrameDuration);
        }
        Ok(Self(bytes))
    }

    /// The Opus packet.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Returns the Opus packet.
    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

/// Consecutive frames of a piece of music: 1 to 50.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicBlock {
    stream: StreamId,
    from: MusicFrameIndex,
    frames: Vec<MusicFrame>,
}

impl MusicBlock {
    /// Checks and builds the block.
    pub fn new(
        stream: StreamId,
        from: MusicFrameIndex,
        frames: Vec<MusicFrame>,
    ) -> Result<Self, MusicBlockError> {
        if !(1..=MUSIC_BLOCK_FRAMES).contains(&frames.len()) {
            return Err(MusicBlockError::FrameCount {
                actual: frames.len(),
            });
        }
        if from.get() + frames.len() as u64 > MAX_MUSIC_FRAMES {
            return Err(MusicBlockError::TooFar);
        }
        Ok(Self {
            stream,
            from,
            frames,
        })
    }

    /// Piece of music.
    pub fn stream(&self) -> StreamId {
        self.stream
    }

    /// Rank of the first frame.
    pub fn from(&self) -> MusicFrameIndex {
        self.from
    }

    /// Frames, in order.
    pub fn frames(&self) -> &[MusicFrame] {
        &self.frames
    }

    /// Returns the frames, in order.
    pub fn into_frames(self) -> Vec<MusicFrame> {
        self.frames
    }

    /// Writes the binary message.
    pub fn encode(&self) -> Vec<u8> {
        let sizes = self.frames.iter().map(|f| LENGTH_BYTES + f.0.len());
        let mut message = Vec::with_capacity(HEADER_BYTES + sizes.sum::<usize>());
        message.extend_from_slice(&self.stream.0.to_be_bytes());
        // Both fit: at most MAX_MUSIC_FRAMES and MAX_MUSIC_FRAME_BYTES.
        message.extend_from_slice(&(self.from.get() as u32).to_be_bytes());
        for MusicFrame(bytes) in &self.frames {
            message.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
            message.extend_from_slice(bytes);
        }
        message
    }

    /// Reads a binary message: every length is checked against what was
    /// received, and nothing may follow the last frame.
    pub fn decode(message: &[u8]) -> Result<Self, MusicBlockError> {
        let (stream, rest) = take_u32(message)?;
        let (from, mut rest) = take_u32(rest)?;
        let from = MusicFrameIndex::new(from.into()).map_err(|_| MusicBlockError::TooFar)?;
        let mut frames = Vec::new();
        while !rest.is_empty() {
            if frames.len() == MUSIC_BLOCK_FRAMES {
                let actual = MUSIC_BLOCK_FRAMES + 1;
                return Err(MusicBlockError::FrameCount { actual });
            }
            let (length, after) = rest
                .split_first_chunk::<LENGTH_BYTES>()
                .ok_or(MusicBlockError::Truncated)?;
            let length = usize::from(u16::from_be_bytes(*length));
            let (frame, after) = after
                .split_at_checked(length)
                .ok_or(MusicBlockError::Truncated)?;
            frames.push(MusicFrame::new(frame.to_vec())?);
            rest = after;
        }
        Self::new(StreamId(stream), from, frames)
    }
}

fn take_u32(bytes: &[u8]) -> Result<(u32, &[u8]), MusicBlockError> {
    let (number, rest) = bytes
        .split_first_chunk::<4>()
        .ok_or(MusicBlockError::Truncated)?;
    Ok((u32::from_be_bytes(*number), rest))
}
