//! Decoding thread of a watched video (F461): one per video, it decodes the
//! pictures the `screen` session judges decodable, prepares them for the
//! screen and publishes the latest. A decoding error makes a key frame be
//! requested again. One drawn nowhere is still decoded, the pictures that
//! follow need it, but nothing is prepared for the screen ([`Showcase`]). The
//! sound of a share does not go through here: the session gives it directly to
//! the audio engine.

use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use tokio::sync::watch;

use super::MediaError;
use super::display::{LatestPicture, Picture, ViewDecoder};
use super::frame::VideoFrame;
use crate::voice::screen_transport::{DecoderOutlet, ReceivedVideo};

/// Images received awaiting decoding (a quarter second at 30 images
/// per second); beyond that, the session waits for the next key frame.
const DECODE_QUEUE: usize = 8;

/// Can the pictures of a video be seen?
enum Seen {
    Drawn,
    /// Drawn nowhere: only the last picture decoded meanwhile is held.
    Hidden(Option<VideoFrame>),
}

/// Where the pictures of a video are published. Closed for the interface once
/// the session and the decoding thread have both dropped it.
pub(crate) struct Showcase {
    latest: watch::Sender<Option<Picture>>,
    /// Locked only to read or to change it, never while a picture is copied.
    seen: Mutex<Seen>,
}

impl Showcase {
    /// Drawn, without a picture yet.
    pub(crate) fn new() -> (Arc<Self>, LatestPicture) {
        let (latest, pictures) = watch::channel(None);
        let seen = Mutex::new(Seen::Drawn);
        (Arc::new(Self { latest, seen }), pictures)
    }

    /// Nothing is published any more; the last picture stays.
    pub(crate) fn hide(&self) {
        let mut seen = self.seen();
        if matches!(*seen, Seen::Drawn) {
            *seen = Seen::Hidden(None);
        }
    }

    /// Drawn again: the last picture decoded meanwhile comes at once, without
    /// waiting for the next one.
    pub(crate) fn show(&self) {
        let mut seen = self.seen();
        let kept = std::mem::replace(&mut *seen, Seen::Drawn);
        if let Seen::Hidden(Some(frame)) = kept {
            // Under the lock: the thread cannot publish a newer one before.
            self.publish(Picture::Frame(Arc::new(frame)));
        }
    }

    /// The picture to prepare for the screen; `None` if it is kept for later.
    fn take(&self, frame: VideoFrame) -> Option<VideoFrame> {
        match &mut *self.seen() {
            Seen::Drawn => Some(frame),
            Seen::Hidden(last) => {
                *last = Some(frame);
                None
            }
        }
    }

    fn publish(&self, picture: Picture) {
        self.latest.send_replace(Some(picture));
    }

    fn seen(&self) -> MutexGuard<'_, Seen> {
        // Valid whatever the thread that panicked was doing.
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Starts the decoding thread of a video, which publishes in `showcase`;
/// returns the queue to give to the session. The thread stops, and frees its
/// decoder and its buffers, when the session drops that queue.
pub(crate) fn start(
    decoder: ViewDecoder,
    showcase: Arc<Showcase>,
    outlet: DecoderOutlet,
) -> Result<(JoinHandle<()>, SyncSender<ReceivedVideo>), MediaError> {
    let (queue, received) = sync_channel(DECODE_QUEUE);
    let thread = std::thread::Builder::new()
        .name("disvoice-video-decoder".into())
        .spawn(move || decode_loop(decoder, &received, &showcase, &outlet))
        .map_err(|error| MediaError::Unavailable(error.to_string()))?;
    Ok((thread, queue))
}

fn decode_loop(
    mut decoder: ViewDecoder,
    received: &Receiver<ReceivedVideo>,
    showcase: &Showcase,
    outlet: &DecoderOutlet,
) {
    while let Ok(video) = received.recv() {
        let frame = match decoder.decode(&video.data) {
            Ok(Some(frame)) => frame.with_timestamp(video.timestamp),
            Ok(None) => continue,
            Err(error) => {
                tracing::debug!("decoding an image: {error}");
                outlet.decode_failed();
                continue;
            }
        };
        let Some(frame) = showcase.take(frame) else {
            continue;
        };
        match decoder.prepare(frame) {
            Ok(picture) => showcase.publish(picture),
            // The one before stays on screen.
            Err(error) => tracing::warn!("image not prepared for the screen: {error}"),
        }
    }
}

#[cfg(test)]
mod tests;
