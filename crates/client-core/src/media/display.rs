//! Pictures of a video, ready for the screen: prepared by its decoding
//! thread, never by the interface thread, in a few buffers of the system used
//! in turn (T165: a new buffer for each picture costs four times the memory).
//! Where the system has no such buffer, the decoded picture is published as
//! it is.

use std::any::Any;
use std::sync::Arc;

use tokio::sync::watch;

use super::backend::VideoCodecs;
use super::frame::{FrameSize, VideoFrame};
use super::{MediaError, VideoDecoder};

/// Buffers of a video: the one on screen, the one the graphics card still
/// reads, the last one published and the one being filled.
const BUFFERS: usize = 4;

/// Buffer of the system that the interface draws as it is, without a copy.
/// The interface knows its real type.
pub trait DisplayBuffer: Any + Send + Sync {
    /// Size of the pictures it takes.
    fn size(&self) -> FrameSize;

    /// Copies a picture of that size into it.
    fn fill(&mut self, frame: &VideoFrame) -> Result<(), MediaError>;
}

/// Decoded picture, as given to the interface.
#[derive(Clone)]
pub enum Picture {
    /// In memory, still to be converted.
    Frame(Arc<VideoFrame>),
    /// In a buffer of the system, ready. Its buffer is used again once nobody
    /// holds it any more.
    Ready(Arc<dyn DisplayBuffer>),
}

impl Picture {
    /// Size of the picture.
    pub fn size(&self) -> FrameSize {
        match self {
            Self::Frame(frame) => frame.size(),
            Self::Ready(buffer) => buffer.size(),
        }
    }

    /// Picture in memory, the only kind the test codecs give (tests).
    #[cfg(test)]
    pub(crate) fn frame(&self) -> &Arc<VideoFrame> {
        match self {
            Self::Frame(frame) => frame,
            Self::Ready(buffer) => panic!("in a buffer of the system: {:?}", buffer.size()),
        }
    }
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Frame(_) => "Frame",
            Self::Ready(_) => "Ready",
        };
        formatter.debug_tuple(name).field(&self.size()).finish()
    }
}

/// Last picture of a watched video; `None` before the first. A paused video
/// keeps its last one (F465); closed when the video is no longer watched.
pub type LatestPicture = watch::Receiver<Option<Picture>>;

/// Decoder of one video and its display buffers.
pub struct ViewDecoder {
    decoder: Box<dyn VideoDecoder>,
    buffers: DisplayBuffers,
}

impl ViewDecoder {
    /// Opens a decoder. Opening one can take time: never to be called from a
    /// Tokio task.
    pub fn open(codecs: Arc<dyn VideoCodecs>) -> Result<Self, MediaError> {
        Ok(Self {
            decoder: codecs.decoder()?,
            buffers: DisplayBuffers::new(codecs),
        })
    }

    /// Decodes a picture; `None` if the decoder has nothing to show yet.
    pub(crate) fn decode(&mut self, data: &[u8]) -> Result<Option<VideoFrame>, MediaError> {
        self.decoder.decode(data)
    }

    /// Makes a decoded picture ready for the screen.
    pub(crate) fn prepare(&mut self, frame: VideoFrame) -> Result<Picture, MediaError> {
        self.buffers.prepare(frame)
    }
}

/// Display buffers of one video.
pub(crate) struct DisplayBuffers {
    codecs: Arc<dyn VideoCodecs>,
    buffers: [Option<Arc<dyn DisplayBuffer>>; BUFFERS],
    next: usize,
}

impl DisplayBuffers {
    /// None created yet.
    pub(crate) fn new(codecs: Arc<dyn VideoCodecs>) -> Self {
        Self {
            codecs,
            buffers: [const { None }; BUFFERS],
            next: 0,
        }
    }

    /// Makes a picture ready for the screen. Copies it: never to be called
    /// from a Tokio task.
    pub(crate) fn prepare(&mut self, frame: VideoFrame) -> Result<Picture, MediaError> {
        // In turn: the buffer filled the longest ago comes first, so that the
        // graphics card is done with it.
        let first = self.next;
        for index in (first..first + BUFFERS).map(|index| index % BUFFERS) {
            if self.fill(index, &frame)? {
                return Ok(self.publish(index, frame));
            }
        }
        // All of them are held by the interface, or too small: this one is
        // replaced, whoever still holds it keeps it.
        self.buffers[first] = None;
        self.fill(first, &frame)?;
        Ok(self.publish(first, frame))
    }

    /// Fills this buffer, created if it is missing or of another size;
    /// `false` if someone still holds it.
    fn fill(&mut self, index: usize, frame: &VideoFrame) -> Result<bool, MediaError> {
        let slot = &mut self.buffers[index];
        slot.take_if(|buffer| buffer.size() != frame.size());
        if slot.is_none() {
            *slot = self.codecs.display_buffer(frame.size())?;
        }
        match slot {
            Some(buffer) => match Arc::get_mut(buffer) {
                Some(buffer) => buffer.fill(frame).map(|()| true),
                None => Ok(false),
            },
            // No buffer on this system.
            None => Ok(true),
        }
    }

    fn publish(&mut self, index: usize, frame: VideoFrame) -> Picture {
        self.next = (index + 1) % BUFFERS;
        match &self.buffers[index] {
            Some(buffer) => Picture::Ready(Arc::clone(buffer)),
            None => Picture::Frame(Arc::new(frame)),
        }
    }
}

impl std::fmt::Debug for ViewDecoder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ViewDecoder")
    }
}

#[cfg(test)]
mod tests;
