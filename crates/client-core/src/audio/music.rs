//! Sound of the music of the channel (F526, F544): a stereo lane of its own,
//! beside those of the shares, that belongs to nobody. Its buffer is longer
//! than theirs ([`buffer`]).
//!
//! Its level is one gain, worked out in one place ([`heard_level`]): the
//! volume the person chose, the fade under a priority speaker (F433) and the
//! headset. It goes from one frame to the next without a step, down to nothing
//! before a silence and up from it. Muting the headset alone cuts it at once,
//! as it does the voices and the shares (F21).

mod buffer;
#[cfg(all(test, feature = "share"))]
mod tests;
mod volume;

use std::time::Duration;

pub(crate) use volume::ListenVolume;
#[cfg(all(test, feature = "share"))]
pub(crate) use volume::MUSIC_FULL_LEVEL;

use self::buffer::{MusicBuffer, Playout};
use self::volume::{Heard, heard_level};
use super::codec::{STEREO_FRAME_SAMPLES, ShareAudioDecoder};
use super::duck::{Duck, Ramp, Rise};
use super::mixer::add_share;
use super::playback::IDLE_SPEAKER;
use super::settings::MuteState;
use super::{AudioError, FRAME_SAMPLES};
use crate::voice::MusicFrame;

/// 20 ms of interleaved stereo.
type StereoFrame = [f32; STEREO_FRAME_SAMPLES];

/// Crossfade of a jump, in samples per channel: 10 ms.
const CROSSFADE: usize = FRAME_SAMPLES / 2;

/// Music being received.
struct Stream {
    buffer: MusicBuffer,
    decoder: ShareAudioDecoder,
    /// Frames went by without the decoder: what it remembers is no longer what
    /// comes just before.
    stale: bool,
    last_frame: Duration,
}

impl Stream {
    fn new(now: Duration) -> Result<Self, AudioError> {
        Ok(Self {
            buffer: MusicBuffer::new(),
            decoder: ShareAudioDecoder::new()?,
            stale: false,
            last_frame: now,
        })
    }

    /// Decodes what is to be played into `frame`; `false` if there is nothing.
    fn decode(&mut self, playout: &Playout, frame: &mut StereoFrame) -> bool {
        let result = match playout {
            Playout::Silence => {
                self.stale = true;
                return false;
            }
            Playout::Missing | Playout::Ending => self.conceal(frame),
            Playout::Frame(packet) => self.decode_packet(packet, frame),
            Playout::Jump(packet, landing) => {
                let mut after = [0.0; STEREO_FRAME_SAMPLES];
                self.decode_packet(packet, frame)
                    .and_then(|()| self.decode_packet(landing, &mut after))
                    .map(|()| crossfade(frame, &after))
            }
        };
        match result {
            Ok(()) => true,
            Err(error) => {
                tracing::debug!("music decoding: {error}");
                false
            }
        }
    }

    fn decode_packet(&mut self, packet: &[u8], frame: &mut StereoFrame) -> Result<(), AudioError> {
        self.catch_up()?;
        self.decoder
            .decode(packet, frame)
            .or_else(|_| self.conceal(frame))
    }

    fn conceal(&mut self, frame: &mut StereoFrame) -> Result<(), AudioError> {
        self.catch_up()?;
        self.decoder.decode(&[], frame)
    }

    /// A decoder left behind starts afresh.
    fn catch_up(&mut self) -> Result<(), AudioError> {
        if std::mem::take(&mut self.stale) {
            self.decoder.reset()?;
        }
        Ok(())
    }
}

/// Goes from `frame` to `after` in 10 ms, the rest of `frame` being replaced.
fn crossfade(frame: &mut StereoFrame, after: &StereoFrame) {
    let pairs = after.as_chunks::<2>().0;
    for (index, (pair, after)) in frame
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(pairs)
        .enumerate()
    {
        let progress = (index as f32 / CROSSFADE as f32).min(1.0);
        for (sample, after) in pair.iter_mut().zip(after) {
            *sample += (after - *sample) * progress;
        }
    }
}

/// Lane of the music.
pub(crate) struct MusicLane {
    /// `None` before the first frame, and once silent for [`IDLE_SPEAKER`]: a
    /// track may stay open without playing anything.
    stream: Option<Stream>,
    mine: ListenVolume,
    /// Level of the music under the priority speaker of the moment.
    priority: f32,
    /// Fade towards it.
    ramp: Ramp,
    /// Gain at the end of the last frame played; 0 after a silence.
    gain: f32,
    /// End of the music just cut, added to the next frame.
    tail: StereoFrame,
    frame: StereoFrame,
}

impl MusicLane {
    /// Nothing received yet.
    pub(crate) fn new() -> Self {
        Self {
            stream: None,
            mine: ListenVolume::default(),
            priority: 1.0,
            ramp: Ramp::at(1.0),
            gain: 0.0,
            tail: [0.0; STEREO_FRAME_SAMPLES],
            frame: [0.0; STEREO_FRAME_SAMPLES],
        }
    }

    /// My own volume of the music (F526).
    pub(crate) fn set_volume(&mut self, mine: ListenVolume) {
        self.mine = mine;
    }

    /// Whom a priority speaker lowers (F433): the music goes with the shares.
    /// At once where there is nothing to hear yet.
    pub(crate) fn set_duck(&mut self, duck: &Duck) {
        self.priority = duck.share_level();
        if self.stream.is_some() {
            self.ramp.head_for(self.priority, Rise::Slow);
        } else {
            self.ramp = Ramp::at(self.priority);
        }
    }

    /// Files a frame received at `now`.
    pub(crate) fn push(&mut self, frame: MusicFrame, now: Duration) -> Result<(), AudioError> {
        let stream = match &mut self.stream {
            Some(stream) => stream,
            None => self.stream.insert(Stream::new(now)?),
        };
        stream.last_frame = now;
        let index = frame.rtp_time / FRAME_SAMPLES as u64;
        stream.buffer.push(index, frame.payload);
        Ok(())
    }

    /// Adds the next 20 ms to `mix`. Headset muted, nothing is decoded: the
    /// music goes on without being heard.
    pub(crate) fn add_to(&mut self, mix: &mut StereoFrame, now: Duration, headset: MuteState) {
        self.stream
            .take_if(|stream| now.saturating_sub(stream.last_frame) >= IDLE_SPEAKER);
        self.next_frame(mix, headset);
        if headset.plays() {
            add_share(mix, &self.tail, 1.0, 1.0);
        }
        self.tail.fill(0.0);
    }

    /// Forgets what was received (channel left); the end of it is faded out.
    pub(crate) fn forget(&mut self, headset: MuteState) {
        let gain = std::mem::take(&mut self.gain);
        let Some(mut stream) = self.stream.take() else {
            return;
        };
        if gain > 0.0 && headset.plays() && stream.decode(&Playout::Ending, &mut self.frame) {
            add_share(&mut self.tail, &self.frame, gain, 0.0);
        }
        self.ramp = Ramp::at(self.priority);
    }

    fn next_frame(&mut self, mix: &mut StereoFrame, headset: MuteState) {
        self.ramp.skip_frame();
        let from = std::mem::take(&mut self.gain);
        let Some(stream) = &mut self.stream else {
            return;
        };
        let playout = stream.buffer.pop();
        if !headset.plays() {
            stream.stale = true;
            return;
        }
        if !stream.decode(&playout, &mut self.frame) {
            return;
        }
        let to = match playout {
            Playout::Ending | Playout::Silence => 0.0,
            Playout::Frame(_) | Playout::Jump(..) | Playout::Missing => heard_level(Heard {
                mine: self.mine,
                priority: self.ramp.level(),
                headset,
            }),
        };
        add_share(mix, &self.frame, from, to);
        self.gain = to;
    }

    /// Is a decoder open?
    #[cfg(all(test, feature = "share"))]
    pub(crate) fn is_open(&self) -> bool {
        self.stream.is_some()
    }

    /// Will the next frame decoded start afresh, nothing having been decoded
    /// lately?
    #[cfg(all(test, feature = "share"))]
    fn is_stale(&self) -> bool {
        self.stream.as_ref().is_some_and(|stream| stream.stale)
    }
}
