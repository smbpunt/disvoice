//! A GIF decoded one frame at a time (T75: GPUI decodes a GIF whole,
//! about 115 MB for 400×300 on 100 frames; never hand it a GIF). The
//! frames come from a decoder thread of their own, one ahead of the
//! screen: the frame shown, the next one handed over, nothing more. The
//! loop starts again after the last frame; a damaged or oversized frame
//! ends the playing, the last good frame staying on screen.

use std::io::Cursor;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::time::Duration;

use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder as _, Frame, Frames, ImageDecoder as _};

use super::{DisplayError, PictureUse, to_bgra};

/// Shortest delay honoured between two frames: below it, as browsers do,
/// a GIF waits 100 ms (many say 0 and mean "fast").
const SHORTEST_DELAY: Duration = Duration::from_millis(20);
/// Delay of a frame that asks for less than [`SHORTEST_DELAY`].
const DEFAULT_DELAY: Duration = Duration::from_millis(100);

/// How long `frame` stays on screen.
pub fn frame_delay(frame: &Frame) -> Duration {
    let (numerator, denominator) = frame.delay().numer_denom_ms();
    let millis = u64::from(numerator) / u64::from(denominator.max(1));
    let delay = Duration::from_millis(millis);
    if delay < SHORTEST_DELAY {
        DEFAULT_DELAY
    } else {
        delay
    }
}

/// The frames of a GIF, read in a loop on the calling thread. Not `Send`
/// (the decoder of the `image` crate is not): [`GifFrames::stream`] runs
/// it on a thread of its own.
pub struct GifFrames {
    bytes: Arc<[u8]>,
    usage: PictureUse,
    frames: Frames<'static>,
    /// Frames given by the current pass over the file.
    given: usize,
}

impl GifFrames {
    /// Opens the GIF; its first frame is not decoded yet.
    pub fn new(bytes: Arc<[u8]>, usage: PictureUse) -> Result<Self, DisplayError> {
        let frames = open(&bytes, usage)?;
        Ok(Self {
            bytes,
            usage,
            frames,
            given: 0,
        })
    }

    /// Next frame, in BGRA; after the last one, the first again. An
    /// error ends the playing: it is never retried.
    pub fn next_frame(&mut self) -> Result<Frame, DisplayError> {
        loop {
            match self.frames.next() {
                Some(Ok(mut frame)) => {
                    self.given += 1;
                    to_bgra(frame.buffer_mut());
                    return Ok(frame);
                }
                Some(Err(error)) => return Err(DisplayError::of(error)),
                None if self.given == 0 => {
                    return Err(DisplayError::Unreadable("GIF without a frame".to_owned()));
                }
                // End of the pass: again from the first frame.
                None => {
                    self.frames = open(&self.bytes, self.usage)?;
                    self.given = 0;
                }
            }
        }
    }

    /// Frames decoded on a thread of their own, one ahead of the reader.
    pub fn stream(bytes: Arc<[u8]>, usage: PictureUse) -> GifStream {
        // Rendezvous: the thread holds at most the frame it hands over.
        let (sender, frames) = sync_channel(0);
        let spawned = std::thread::Builder::new()
            .name("gif-frames".to_owned())
            .spawn(move || decode_into(bytes, usage, &sender));
        if let Err(error) = spawned {
            tracing::warn!("GIF decoder thread not started: {error}");
        }
        GifStream { frames }
    }
}

fn open(bytes: &Arc<[u8]>, usage: PictureUse) -> Result<Frames<'static>, DisplayError> {
    let mut decoder = GifDecoder::new(Cursor::new(Arc::clone(bytes))).map_err(DisplayError::of)?;
    decoder
        .set_limits(usage.limits())
        .map_err(DisplayError::of)?;
    // The file's own canvas, whatever the sender announced.
    let (width, height) = decoder.dimensions();
    if !usage.plays(u64::from(width), u64::from(height)) {
        return Err(DisplayError::TooLarge);
    }
    Ok(decoder.into_frames())
}

/// Body of the decoder thread: ends with the first error, or when the
/// reader is gone.
fn decode_into(
    bytes: Arc<[u8]>,
    usage: PictureUse,
    sender: &SyncSender<Result<Frame, DisplayError>>,
) {
    let mut frames = match GifFrames::new(bytes, usage) {
        Ok(frames) => frames,
        Err(error) => {
            let _ = sender.send(Err(error));
            return;
        }
    };
    loop {
        let next = frames.next_frame();
        let failed = next.is_err();
        if sender.send(next).is_err() || failed {
            return;
        }
    }
}

/// Frames of a GIF decoded on their own thread; dropping it stops the
/// thread after the frame it is decoding.
pub struct GifStream {
    frames: Receiver<Result<Frame, DisplayError>>,
}

impl GifStream {
    /// Next frame; waits for the decoder: never on the interface thread.
    /// `None` once the thread is over (after an error).
    pub fn next_frame(&self) -> Option<Result<Frame, DisplayError>> {
        self.frames.recv().ok()
    }
}

#[cfg(test)]
#[path = "gif_tests.rs"]
mod tests;
