//! Thread of the outgoing share sound: 48 kHz stereo from the source → stereo
//! Opus → session. Neither echo cancellation nor noise reduction. While nobody
//! receives the share, the sound is read and dropped. The sound may change or
//! go away with the source (F456): the frames are numbered on the common clock,
//! and never go back. Silence may take its place ([`SoundSwitch`]).

use std::sync::Arc;
use std::time::Duration;

use super::hub::{Hub, SoundNumber};
use super::sound_switch::{SharedSound, SoundSwitch};
use crate::audio::codec::{STEREO_FRAME_SAMPLES, ShareAudioEncoder};
use crate::media::traits::AudioQueue;
use crate::voice::OutgoingFrame;

/// Pause of the sound thread when a frame is not yet complete.
const AUDIO_POLL: Duration = Duration::from_millis(5);

/// Longest wait of a source with sound, for a share that has none.
const SILENT_POLL: Duration = Duration::from_millis(50);

/// Duration of a frame.
const FRAME_MS: u128 = 20;

/// Sound being sent.
struct Source {
    number: SoundNumber,
    queue: AudioQueue,
}

/// Sound thread: source → stereo Opus → session.
pub(super) struct AudioWorker {
    hub: Arc<Hub>,
    encoder: ShareAudioEncoder,
    switch: SoundSwitch,
    source: Option<Source>,
    /// Number of the next frame.
    sequence: u64,
}

impl AudioWorker {
    pub(super) fn new(hub: Arc<Hub>, encoder: ShareAudioEncoder, switch: SoundSwitch) -> Self {
        Self {
            hub,
            encoder,
            switch,
            source: None,
            sequence: 0,
        }
    }

    pub(super) fn run(mut self) {
        while !self.hub.is_closed() {
            self.follow_source();
            if !self.step() {
                let pause = match self.source {
                    Some(_) => AUDIO_POLL,
                    None => SILENT_POLL,
                };
                std::thread::sleep(pause);
            }
        }
    }

    /// The source changed: the previous one is released, and the frames go on
    /// at the instant of the change, as after a silence.
    fn follow_source(&mut self) {
        let Some((number, queue, at)) = self.hub.take_sound() else {
            return;
        };
        self.source = queue.map(|queue| Source { number, queue });
        let now = u64::try_from(at.as_millis() / FRAME_MS).unwrap_or(u64::MAX);
        self.sequence = self.sequence.max(now);
    }

    /// Sends the next frame; `false` if there is none yet.
    fn step(&mut self) -> bool {
        let Some(Source { number, queue }) = &mut self.source else {
            return false;
        };
        let Ok(chunk) = queue.samples.read_chunk(STEREO_FRAME_SAMPLES) else {
            return false;
        };
        let mut samples = [0.0; STEREO_FRAME_SAMPLES];
        let (first, second) = chunk.as_slices();
        samples[..first.len()].copy_from_slice(first);
        samples[first.len()..].copy_from_slice(second);
        chunk.commit_all();
        let sequence = self.sequence;
        self.sequence += 1;
        // Late session, or nobody to hear it: the frame is lost, like a
        // late packet.
        if !self.hub.hears(*number) {
            return true;
        }
        match self.switch.sound() {
            SharedSound::Captured => {}
            SharedSound::Silence => samples = [0.0; STEREO_FRAME_SAMPLES],
        }
        match self.encoder.encode(&samples) {
            Ok(packet) => {
                let payload = packet.to_vec();
                self.hub
                    .send_sound(*number, OutgoingFrame { sequence, payload });
            }
            Err(error) => tracing::debug!("share sound encoding: {error}"),
        }
        true
    }
}
