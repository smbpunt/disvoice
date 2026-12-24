//! Receive chain, without device: received Opus frames → per-speaker
//! jitter buffer → decoding (loss concealment) → per-user
//! volume (F24) → mixing, in 20 ms frames at 48 kHz. The interface
//! sounds (F58) are added to the mix.
//!
//! The watched share's sound (F122, F123) follows the same path in its
//! own lane: jitter buffer, stereo decoding, share volume, then
//! added to the voice (mono, copied left and right) in the played
//! stereo frame. "Headset muted" mutes it too. The limiter goes through
//! only once, on the final stereo frame ([`PlaybackPipeline::render`]).
//!
//! Under a priority speaker (F433), each voice and the share go through their
//! own fade, on top of their volume; the interface sounds do not.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use disvoice_protocol::UserId;

use super::codec::{STEREO_FRAME_SAMPLES, ShareAudioDecoder, VoiceDecoder};
use super::cue::{CueKind, CuePlayer};
use super::duck::{Duck, Ramp, Rise};
use super::jitter::{JitterBuffer, Playout};
use super::mixer::{add_share, add_voice, limit, spread};
use super::settings::{CueVolume, MuteState, UserVolume};
use super::{AudioError, FRAME_SAMPLES, IncomingFrame};

/// A speaker silent for this delay is forgotten (buffer and decoder).
const IDLE_SPEAKER: Duration = Duration::from_secs(10);

/// Voice of another participant.
struct Speaker {
    jitter: JitterBuffer,
    decoder: VoiceDecoder,
    last_frame: Duration,
    ramp: Ramp,
}

/// Watched share's sound: that of a single sharer at a time.
struct ShareStream {
    sharer: UserId,
    jitter: JitterBuffer,
    decoder: ShareAudioDecoder,
    last_frame: Duration,
    ramp: Ramp,
}

/// Receive chain.
pub(crate) struct PlaybackPipeline {
    speakers: HashMap<UserId, Speaker>,
    volumes: BTreeMap<UserId, UserVolume>,
    mute: MuteState,
    duck: Duck,
    cues: CuePlayer,
    voice: [f32; FRAME_SAMPLES],
    mix: [f32; FRAME_SAMPLES],
    /// T165: one lane per watched share.
    shares: [Option<ShareStream>; 3],
    share_volume: UserVolume,
    share_frame: [f32; STEREO_FRAME_SAMPLES],
    stereo: [f32; STEREO_FRAME_SAMPLES],
}

impl PlaybackPipeline {
    /// Receive chain, with its interface sound player.
    pub(crate) fn new(
        volumes: BTreeMap<UserId, UserVolume>,
        mute: MuteState,
        cues: CuePlayer,
    ) -> Self {
        Self {
            speakers: HashMap::new(),
            volumes,
            mute,
            duck: Duck::Off,
            cues,
            voice: [0.0; FRAME_SAMPLES],
            mix: [0.0; FRAME_SAMPLES],
            shares: [None, None, None],
            share_volume: UserVolume::NORMAL,
            share_frame: [0.0; STEREO_FRAME_SAMPLES],
            stereo: [0.0; STEREO_FRAME_SAMPLES],
        }
    }

    /// Volume of the interface sounds (F60).
    pub(crate) fn set_cue_volume(&mut self, volume: CueVolume) {
        self.cues.set_volume(volume);
    }

    /// Starts an interface sound (F58), already allowed by the model
    /// (`cue_allowed`, F138) or asked through "Listen" (F359).
    pub(crate) fn play_cue(&mut self, kind: CueKind) {
        self.cues.start(kind);
    }

    /// Is an interface sound in progress?
    pub(crate) fn cue_playing(&self) -> bool {
        self.cues.is_playing()
    }

    /// Forgets the voices and the received share sound (channel left); an
    /// interface sound in progress continues.
    pub(crate) fn forget_voices(&mut self) {
        self.speakers.clear();
        self.shares = [None, None, None];
    }

    /// Whom a priority speaker lowers (F433): each source heads there from its
    /// current level.
    pub(crate) fn set_duck(&mut self, duck: Duck) {
        for (user, speaker) in &mut self.speakers {
            let (level, rise) = (duck.voice_level(*user), duck.voice_rise(*user));
            speaker.ramp.head_for(level, rise);
        }
        for stream in self.shares.iter_mut().flatten() {
            stream.ramp.head_for(duck.share_level(), Rise::Slow);
        }
        self.duck = duck;
    }

    /// Volume of the watched share (F123), separate from that of the voices.
    pub(crate) fn set_share_volume(&mut self, volume: UserVolume) {
        self.share_volume = volume;
    }

    /// Files a share sound frame received at `now`. A frame from
    /// another sharer (switch) replaces the lane: different clocks.
    pub(crate) fn push_share(
        &mut self,
        frame: IncomingFrame,
        now: Duration,
    ) -> Result<(), AudioError> {
        let known = |lane: &Option<ShareStream>| {
            lane.as_ref().is_some_and(|stream| stream.sharer == frame.user_id)
        };
        let lane = self
            .shares
            .iter()
            .position(known)
            .or_else(|| self.shares.iter().position(Option::is_none))
            .unwrap_or(0);
        if !known(&self.shares[lane]) {
            self.shares[lane] = Some(ShareStream {
                sharer: frame.user_id,
                jitter: JitterBuffer::new(),
                decoder: ShareAudioDecoder::new()?,
                last_frame: now,
                ramp: Ramp::at(self.duck.share_level()),
            });
        }
        let Some(stream) = self.shares[lane].as_mut() else {
            return Ok(());
        };
        stream.last_frame = now;
        let index = frame.rtp_time / FRAME_SAMPLES as u64;
        stream.jitter.push(index, frame.payload, now);
        Ok(())
    }

    /// Adds the share sound to the mono frame `voice` (voice, interface
    /// sounds, microphone test playback) and returns the interleaved
    /// stereo frame to play, passed once through the limiter.
    pub(crate) fn render(
        &mut self,
        voice: &[f32; FRAME_SAMPLES],
        now: Duration,
    ) -> &[f32; STEREO_FRAME_SAMPLES] {
        spread(voice, &mut self.stereo);
        for lane in &mut self.shares {
            if lane
                .as_ref()
                .is_some_and(|stream| now.saturating_sub(stream.last_frame) >= IDLE_SPEAKER)
            {
                *lane = None;
            }
        }
        for stream in self.shares.iter_mut().flatten() {
            let playout = stream.jitter.pop(now);
            if self.mute.plays() && decode_share(stream, playout, &mut self.share_frame) {
                stream.ramp.fade(&mut self.share_frame, 2);
                add_share(&mut self.stereo, &self.share_frame, self.share_volume);
            } else {
                stream.ramp.skip_frame();
            }
        }
        limit(&mut self.stereo);
        &self.stereo
    }

    pub(crate) fn set_volume(&mut self, user: UserId, volume: UserVolume) {
        self.volumes.insert(user, volume);
    }

    /// Replaces all the volumes (other server, other identifiers).
    pub(crate) fn set_volumes(&mut self, volumes: BTreeMap<UserId, UserVolume>) {
        self.volumes = volumes;
    }

    /// Headset muted (F21): nothing is played any more, interface sound included,
    /// except "Headset muted" which finishes playing (F137).
    pub(crate) fn set_mute(&mut self, mute: MuteState) {
        self.mute = mute;
        if !mute.plays() {
            self.cues.deafen();
        }
    }

    /// Files a frame received at `now`.
    pub(crate) fn push(&mut self, frame: IncomingFrame, now: Duration) -> Result<(), AudioError> {
        let speaker = match self.speakers.entry(frame.user_id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(Speaker {
                jitter: JitterBuffer::new(),
                decoder: VoiceDecoder::new()?,
                last_frame: now,
                ramp: Ramp::at(self.duck.voice_level(frame.user_id)),
            }),
        };
        speaker.last_frame = now;
        let index = frame.rtp_time / FRAME_SAMPLES as u64;
        speaker.jitter.push(index, frame.payload, now);
        Ok(())
    }

    /// Mixes the next 20 ms, at `now`: voices, then interface sound, without
    /// the limiter (it goes through [`Self::render`]).
    pub(crate) fn voices(&mut self, now: Duration) -> &[f32; FRAME_SAMPLES] {
        self.mix.fill(0.0);
        self.speakers
            .retain(|_, speaker| now.saturating_sub(speaker.last_frame) < IDLE_SPEAKER);
        for (user, speaker) in &mut self.speakers {
            let playout = speaker.jitter.pop(now);
            if !self.mute.plays() || !decode(speaker, playout, &mut self.voice) {
                speaker.ramp.skip_frame();
                continue;
            }
            speaker.ramp.fade(&mut self.voice, 1);
            let volume = self.volumes.get(user).copied().unwrap_or_default();
            add_voice(&mut self.mix, &self.voice, volume);
        }
        self.cues.add_to(&mut self.mix);
        &self.mix
    }
}

/// Decodes or conceals the speaker's frame; `false` if there is nothing to play.
fn decode(speaker: &mut Speaker, playout: Playout, voice: &mut [f32; FRAME_SAMPLES]) -> bool {
    let result = match playout {
        Playout::Idle => return false,
        Playout::Frame(packet) => speaker
            .decoder
            .decode(&packet, voice)
            .or_else(|_| speaker.decoder.conceal(voice)),
        Playout::Lost => speaker.decoder.conceal(voice),
    };
    match result {
        Ok(()) => true,
        Err(error) => {
            tracing::debug!("voice decoding: {error}");
            false
        }
    }
}

/// Decodes or conceals the share's frame; `false` if there is nothing to play.
fn decode_share(
    stream: &mut ShareStream,
    playout: Playout,
    frame: &mut [f32; STEREO_FRAME_SAMPLES],
) -> bool {
    let result = match playout {
        Playout::Idle => return false,
        Playout::Frame(packet) => stream
            .decoder
            .decode(&packet, frame)
            .or_else(|_| stream.decoder.decode(&[], frame)),
        Playout::Lost => stream.decoder.decode(&[], frame),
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
