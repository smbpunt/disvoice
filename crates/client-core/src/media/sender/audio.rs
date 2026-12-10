//! Thread of the outgoing share sound: 48 kHz stereo from the source → stereo
//! Opus → session. Neither echo cancellation nor noise reduction.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::audio::codec::{STEREO_FRAME_SAMPLES, ShareAudioEncoder};
use crate::media::traits::AudioQueue;
use crate::voice::OutgoingFrame;
use crate::voice::screen_transport::ScreenOutlet;

/// Pause of the sound thread when a frame is not yet complete.
pub(super) const AUDIO_POLL: Duration = Duration::from_millis(5);

/// Sound thread: source → stereo Opus → session.
pub(super) struct AudioWorker {
    pub(super) queue: AudioQueue,
    pub(super) encoder: ShareAudioEncoder,
    pub(super) outlet: ScreenOutlet,
    pub(super) stop: Arc<AtomicBool>,
}

impl AudioWorker {
    pub(super) fn run(mut self) {
        let mut frame = [0.0; STEREO_FRAME_SAMPLES];
        let mut sequence = 0u64;
        while !self.stop.load(Ordering::Relaxed) && !self.outlet.is_closed() {
            let Ok(chunk) = self.queue.samples.read_chunk(STEREO_FRAME_SAMPLES) else {
                std::thread::sleep(AUDIO_POLL);
                continue;
            };
            let (first, second) = chunk.as_slices();
            frame[..first.len()].copy_from_slice(first);
            frame[first.len()..].copy_from_slice(second);
            chunk.commit_all();
            match self.encoder.encode(&frame) {
                Ok(packet) => {
                    let payload = packet.to_vec();
                    // Late session: the frame is lost, like a late
                    // packet.
                    self.outlet.audio(OutgoingFrame { sequence, payload });
                }
                Err(error) => tracing::debug!("share sound encoding: {error}"),
            }
            sequence += 1;
        }
        self.queue.closed.store(true, Ordering::Relaxed);
    }
}
