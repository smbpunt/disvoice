//! Decoding thread of a watched video (F461): one per video, it decodes the
//! pictures the `screen` session judges decodable, prepares them for the
//! screen and publishes the latest. A decoding error makes a key frame be
//! requested again. The sound of a share does not go through here: the
//! session gives it directly to the audio engine.

use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::JoinHandle;

use tokio::sync::watch;

use super::MediaError;
use super::display::{Picture, ViewDecoder};
use crate::voice::screen_transport::{DecoderOutlet, ReceivedVideo};

/// Images received awaiting decoding (a quarter second at 30 images
/// per second); beyond that, the session waits for the next key frame.
const DECODE_QUEUE: usize = 8;

/// Starts the decoding thread of a video, which publishes in `latest`;
/// returns the queue to give to the session. The thread stops, and frees its
/// decoder and its buffers, when the session drops that queue.
pub(crate) fn start(
    decoder: ViewDecoder,
    latest: watch::Sender<Option<Picture>>,
    outlet: DecoderOutlet,
) -> Result<(JoinHandle<()>, SyncSender<ReceivedVideo>), MediaError> {
    let (queue, received) = sync_channel(DECODE_QUEUE);
    let thread = std::thread::Builder::new()
        .name("disvoice-video-decoder".into())
        .spawn(move || decode_loop(decoder, &received, &latest, &outlet))
        .map_err(|error| MediaError::Unavailable(error.to_string()))?;
    Ok((thread, queue))
}

fn decode_loop(
    mut decoder: ViewDecoder,
    received: &Receiver<ReceivedVideo>,
    latest: &watch::Sender<Option<Picture>>,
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
        match decoder.prepare(frame) {
            Ok(picture) => {
                latest.send_replace(Some(picture));
            }
            // The one before stays on screen.
            Err(error) => tracing::warn!("image not prepared for the screen: {error}"),
        }
    }
}
