//! Sounds of the watched shares (F123, F463): three fixed lanes, one per
//! share heard, each with its jitter buffer, its stereo decoder, its volume
//! and its fade under a priority speaker (F433).
//!
//! Which shares are heard is said by the caller, whole list each time
//! ([`HeardShares`]). A share that leaves it gives its lane back at once,
//! with what waited in it: its next frame, faded out, is kept in a tail
//! shared by the three, so that the cut makes no click and a fourth share can
//! take the lane right away. What still arrives of a share that is not in the
//! list is thrown away.

use std::collections::BTreeMap;
use std::time::Duration;

use disvoice_protocol::{MAX_SHARES_PER_CHANNEL, UserId};

use super::codec::{STEREO_FRAME_SAMPLES, ShareAudioDecoder};
use super::duck::{Duck, Ramp, Rise};
use super::jitter::{JitterBuffer, Playout};
use super::mixer::add_share;
use super::playback::IDLE_SPEAKER;
use super::settings::UserVolume;
use super::{AudioError, FRAME_SAMPLES, IncomingFrame};

/// 20 ms of interleaved stereo.
type StereoFrame = [f32; STEREO_FRAME_SAMPLES];

/// Shares to be heard, each at its own volume: as many as a channel has, at
/// most.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HeardShares(BTreeMap<UserId, UserVolume>);

impl HeardShares {
    /// These shares, by sharer. Beyond the number of lanes, the others are
    /// not heard.
    pub(crate) fn new(shares: impl IntoIterator<Item = (UserId, UserVolume)>) -> Self {
        Self(shares.into_iter().take(MAX_SHARES_PER_CHANNEL).collect())
    }
}

/// What is received of a share.
struct Stream {
    jitter: JitterBuffer,
    decoder: ShareAudioDecoder,
    last_frame: Duration,
}

/// Lane of a share.
struct Lane {
    sharer: UserId,
    /// `None` before the first frame, and once silent for [`IDLE_SPEAKER`].
    stream: Option<Stream>,
    /// Fade under a priority speaker.
    ramp: Ramp,
    volume: UserVolume,
    /// Gain at the end of the last frame played; 0 after a silence: the sound
    /// comes back without a click.
    gain: f32,
}

impl Lane {
    /// Next frame of the share into `frame`, faded by the priority; `false`
    /// if there is nothing to play.
    fn next_frame(&mut self, now: Duration, plays: bool, frame: &mut StereoFrame) -> bool {
        let played = self.stream.as_mut().is_some_and(|stream| {
            let playout = stream.jitter.pop(now);
            plays && decode(&mut stream.decoder, playout, frame)
        });
        if played {
            self.ramp.fade(frame, 2);
        } else {
            self.ramp.skip_frame();
        }
        played
    }
}

/// The three lanes.
pub(crate) struct ShareLanes {
    lanes: [Option<Lane>; MAX_SHARES_PER_CHANNEL],
    /// Level of the shares under the priority speaker of the moment.
    level: f32,
    /// End of the shares just cut, added to the next frame.
    tail: StereoFrame,
    frame: StereoFrame,
}

impl ShareLanes {
    /// Nothing heard.
    pub(crate) fn new() -> Self {
        Self {
            lanes: [const { None }; MAX_SHARES_PER_CHANNEL],
            level: 1.0,
            tail: [0.0; STEREO_FRAME_SAMPLES],
            frame: [0.0; STEREO_FRAME_SAMPLES],
        }
    }

    /// Shares to be heard from now on. `plays`: the headset is not muted.
    pub(crate) fn follow(&mut self, heard: &HeardShares, now: Duration, plays: bool) {
        for slot in &mut self.lanes {
            let Some(lane) = slot else { continue };
            if let Some(volume) = heard.0.get(&lane.sharer) {
                lane.volume = *volume;
                continue;
            }
            if lane.next_frame(now, plays, &mut self.frame) {
                add_share(&mut self.tail, &self.frame, lane.gain, 0.0);
            }
            *slot = None;
        }
        for (sharer, volume) in &heard.0 {
            if self.lane(*sharer).is_some() {
                continue;
            }
            // Three lanes, three shares at most: there is always one.
            if let Some(free) = self.lanes.iter_mut().find(|slot| slot.is_none()) {
                *free = Some(Lane {
                    sharer: *sharer,
                    stream: None,
                    ramp: Ramp::at(self.level),
                    volume: *volume,
                    gain: 0.0,
                });
            }
        }
    }

    /// Whom a priority speaker lowers (F433): every lane, from its current
    /// level; at once where there is nothing to hear yet.
    pub(crate) fn set_duck(&mut self, duck: &Duck) {
        self.level = duck.share_level();
        for lane in self.lanes.iter_mut().flatten() {
            match lane.stream {
                Some(_) => lane.ramp.head_for(self.level, Rise::Slow),
                None => lane.ramp = Ramp::at(self.level),
            }
        }
    }

    /// Files a frame received at `now`; thrown away if its share is not
    /// heard.
    pub(crate) fn push(&mut self, frame: IncomingFrame, now: Duration) -> Result<(), AudioError> {
        let Some(lane) = self.lane(frame.user_id) else {
            return Ok(());
        };
        let stream = match &mut lane.stream {
            Some(stream) => stream,
            None => lane.stream.insert(Stream {
                jitter: JitterBuffer::new(),
                decoder: ShareAudioDecoder::new()?,
                last_frame: now,
            }),
        };
        stream.last_frame = now;
        let index = frame.rtp_time / FRAME_SAMPLES as u64;
        stream.jitter.push(index, frame.payload, now);
        Ok(())
    }

    /// Adds the next 20 ms of every share to `mix`; nothing if the headset is
    /// muted.
    pub(crate) fn add_to(&mut self, mix: &mut StereoFrame, now: Duration, plays: bool) {
        for lane in self.lanes.iter_mut().flatten() {
            let idle = |stream: &mut Stream| now.saturating_sub(stream.last_frame) >= IDLE_SPEAKER;
            lane.stream.take_if(idle);
            if !lane.next_frame(now, plays, &mut self.frame) {
                lane.gain = 0.0;
                continue;
            }
            let gain = lane.volume.factor();
            add_share(mix, &self.frame, lane.gain, gain);
            lane.gain = gain;
        }
        if plays {
            add_share(mix, &self.tail, 1.0, 1.0);
        }
        self.tail.fill(0.0);
    }

    /// Forgets what was received (channel left): the shares still to be heard
    /// start afresh.
    pub(crate) fn forget(&mut self) {
        self.tail.fill(0.0);
        for lane in self.lanes.iter_mut().flatten() {
            lane.stream = None;
            lane.gain = 0.0;
        }
    }

    fn lane(&mut self, sharer: UserId) -> Option<&mut Lane> {
        let mut lanes = self.lanes.iter_mut().flatten();
        lanes.find(|lane| lane.sharer == sharer)
    }

    /// Sharers who hold a lane, and whether a decoder is open for them.
    #[cfg(test)]
    pub(crate) fn held(&self) -> Vec<(UserId, bool)> {
        let lanes = self.lanes.iter().flatten();
        lanes
            .map(|lane| (lane.sharer, lane.stream.is_some()))
            .collect()
    }
}

/// Decodes or conceals a frame; `false` if there is nothing to play.
fn decode(decoder: &mut ShareAudioDecoder, playout: Playout, frame: &mut StereoFrame) -> bool {
    let result = match playout {
        Playout::Idle => return false,
        Playout::Frame(packet) => decoder
            .decode(&packet, frame)
            .or_else(|_| decoder.decode(&[], frame)),
        Playout::Lost => decoder.decode(&[], frame),
    };
    match result {
        Ok(()) => true,
        Err(error) => {
            tracing::debug!("share sound decoding: {error}");
            false
        }
    }
}

#[cfg(test)]
mod tests;
