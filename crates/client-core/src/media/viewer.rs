//! Watched share (F120, F123): a dedicated thread decodes the images the
//! `screen` session judges decodable and publishes the latest for
//! display. A decoding error makes a key frame be requested again. The share
//! sound does not go through here: the session gives it directly to the
//! audio engine, which plays it at its volume.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::JoinHandle;

use tokio::sync::watch;

use super::MediaError;
use super::frame::VideoFrame;
use super::traits::VideoDecoder;
use crate::voice::screen_transport::{DecoderOutlet, ReceivedVideo};

/// Images received awaiting decoding (a quarter second at 30 images
/// per second); beyond that, the session waits for the next key frame.
const DECODE_QUEUE: usize = 8;

/// Latest decoded image of the watched share; `None` before the first.
pub type LatestFrame = watch::Receiver<Option<Arc<VideoFrame>>>;

/// Watched share: decoding thread.
pub(crate) struct ShareViewer {
    thread: JoinHandle<()>,
    frames: LatestFrame,
}

impl ShareViewer {
    /// Starts the decoding thread; returns the queue to give to the session.
    pub(crate) fn start(
        decoder: Box<dyn VideoDecoder>,
        outlet: DecoderOutlet,
    ) -> Result<(Self, SyncSender<ReceivedVideo>), MediaError> {
        let (queue, received) = sync_channel(DECODE_QUEUE);
        let (latest, frames) = watch::channel(None);
        let thread = std::thread::Builder::new()
            .name("disvoice-share-decoder".into())
            .spawn(move || decode_loop(decoder, &received, &latest, &outlet))
            .map_err(|error| MediaError::Unavailable(error.to_string()))?;
        Ok((Self { thread, frames }, queue))
    }

    /// Latest decoded image.
    pub(crate) fn frames(&self) -> LatestFrame {
        self.frames.clone()
    }

    /// Waits for the end of the thread, which stops when the session drops its queue.
    pub(crate) async fn join(self) {
        let thread = self.thread;
        if tokio::task::spawn_blocking(move || thread.join())
            .await
            .is_err()
        {
            tracing::warn!("decoding thread stop interrupted");
        }
    }
}

fn decode_loop(
    mut decoder: Box<dyn VideoDecoder>,
    received: &Receiver<ReceivedVideo>,
    latest: &watch::Sender<Option<Arc<VideoFrame>>>,
    outlet: &DecoderOutlet,
) {
    while let Ok(video) = received.recv() {
        match decoder.decode(&video.data) {
            Ok(Some(frame)) => {
                latest.send_replace(Some(Arc::new(frame.with_timestamp(video.timestamp))));
            }
            Ok(None) => {}
            Err(error) => {
                tracing::debug!("decoding an image: {error}");
                outlet.decode_failed();
            }
        }
    }
}
