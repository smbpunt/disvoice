//! Bitrate and pacing of an outgoing video (F121, F125, F473), pure logic: according to the
//! chosen mode, the server's ceiling and the session's bandwidth estimate,
//! how many kbit/s and frames per second to ask of the
//! encoder. The resolution never drops here: when bitrate is lacking,
//! it is the frames per second that drop (F121).
//!
//! The server counts the share's image and sound in the same ceiling, and
//! never relays an image larger than one second of ceiling there
//! (`docs/PROTOCOL.md`, "Bitrate"): key frames are therefore kept under
//! half a second of ceiling, and a key frame that is too big lowers the
//! requested bitrate.

use std::time::{Duration, Instant};

use disvoice_protocol::{FrameRate, VideoDefinition, VideoLimits};
use serde::{Deserialize, Serialize};

use super::frame::FrameSize;

pub(crate) mod split;
mod terms;

pub(crate) use terms::{Terms, VersionTerms};

/// Bitrate of the share sound, counted by the server in the same ceiling.
const SHARE_AUDIO_KBPS: u32 = 128;

/// Minimum pace: below it, the share is no longer watchable, better
/// a blurry image than none.
const MIN_FRAME_RATE: u32 = 5;

/// Minimum bitrate requested of the encoder, in kbit/s. At 5 frames per second,
/// that leaves 50 kbit per image: a 1080p screen that changes little (text,
/// windows) stays readable, whereas below it a hardware encoder
/// no longer holds its target or returns unreadable images. It stays under the lowest
/// server ceiling once the sound and the margin are deducted (1,000 kbit/s
/// give 741 kbit/s): only a lower bandwidth estimate
/// is exceeded, and a blurry image is then better than none.
const MIN_BITRATE_KBPS: u32 = 250;

/// Bitrate reduction at each key frame that is too big, in percent.
const OVERSIZE_STEP_PERCENT: u32 = 70;

/// Maximum cumulative reduction, in percent of the permitted bitrate.
const OVERSIZE_FLOOR_PERCENT: u32 = 30;

/// Delay without a too-big key frame after which the bitrate returns.
const OVERSIZE_RECOVERY: Duration = Duration::from_secs(10);

/// Share pace (F121).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Smoothness {
    /// 30 frames per second, by default.
    #[default]
    Standard,
    /// "Smooth": 60 frames per second, with a hardware encoder.
    Fluid,
}

impl Smoothness {
    /// Every pace, from the lowest.
    pub const ALL: [Self; 2] = [Self::Standard, Self::Fluid];

    /// Frames per second targeted.
    pub fn frame_rate(self) -> u32 {
        match self {
            Self::Standard => 30,
            Self::Fluid => 60,
        }
    }

    /// The highest one the server allows (F472).
    pub(crate) fn highest(limits: &VideoLimits) -> Self {
        match limits.share_frame_rate {
            FrameRate::Fps30 => Self::Standard,
            FrameRate::Fps60 => Self::Fluid,
        }
    }
}

/// Share resolution (F121), from the smallest.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Definition {
    /// Up to 720p.
    Hd,
    /// Up to 1080p, by default.
    #[default]
    FullHd,
    /// "Source": up to 1440p.
    Source,
}

impl Definition {
    /// Every definition, from the smallest.
    pub const ALL: [Self; 3] = [Self::Hd, Self::FullHd, Self::Source];

    /// Maximum size of the captured images.
    pub fn max_size(self) -> FrameSize {
        match self {
            Self::Hd => FrameSize::HD,
            Self::FullHd => FrameSize::FULL_HD,
            Self::Source => FrameSize::QUAD_HD,
        }
    }

    /// The highest one the server allows (F472).
    pub(crate) fn highest(limits: &VideoLimits) -> Self {
        match limits.share_definition.get() {
            // The first does not exist for a share.
            VideoDefinition::P480 | VideoDefinition::P720 => Self::Hd,
            VideoDefinition::P1080 => Self::FullHd,
            VideoDefinition::P1440 => Self::Source,
        }
    }
}

/// Quality chosen by the sharer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShareQuality {
    /// Maximum resolution.
    pub definition: Definition,
    /// Target pace.
    pub smoothness: Smoothness,
}

impl ShareQuality {
    /// The same, brought down to what the server allows (F454, F472).
    pub(crate) fn within(self, limits: &VideoLimits) -> Self {
        let smoothness = match Smoothness::highest(limits) {
            Smoothness::Standard => Smoothness::Standard,
            Smoothness::Fluid => self.smoothness,
        };
        Self {
            definition: self.definition.min(Definition::highest(limits)),
            smoothness,
        }
    }

    /// Bitrates targeted and at most, in kbit/s: less in 720p.
    fn aim(self) -> EncoderTarget {
        let (bitrate_kbps, max_bitrate_kbps) = match (self.definition, self.smoothness) {
            (Definition::Hd, Smoothness::Standard) => (2_500, 4_000),
            (Definition::FullHd | Definition::Source, Smoothness::Standard)
            | (Definition::Hd, Smoothness::Fluid) => (4_000, 6_000),
            (Definition::FullHd | Definition::Source, Smoothness::Fluid) => (6_000, 8_000),
        };
        EncoderTarget {
            bitrate_kbps,
            max_bitrate_kbps,
            frame_rate: self.smoothness.frame_rate(),
        }
    }
}

/// What is asked of the encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncoderTarget {
    /// Target average bitrate, in kbit/s.
    pub bitrate_kbps: u32,
    /// Peak bitrate tolerated, in kbit/s.
    pub max_bitrate_kbps: u32,
    /// Images per second.
    pub frame_rate: u32,
}

/// Fate of an encoded key frame, according to its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyframeVerdict {
    /// Under half a second of ceiling: sent.
    Send,
    /// Between half a second and one second of ceiling: sent (it goes through if
    /// nothing is in debt), but the bitrate drops.
    SendAndSlowDown,
    /// More than one second of ceiling: the server would never relay it.
    /// It is not sent, the bitrate drops and another is requested.
    Drop,
    /// More than one second of ceiling while the bitrate is already at its
    /// lowest: the share cannot go out at this ceiling. It is not
    /// sent; another is requested, in case the image changes or the
    /// ceiling rises.
    Unsendable,
}

/// Bitrate of a version of an outgoing video.
#[derive(Debug, Clone)]
pub(crate) struct Pacing {
    terms: VersionTerms,
    /// What the link leaves to this version, in kbit/s ([`split::room`]).
    room_kbps: Option<u32>,
    /// Bitrate allowed after too-big key frames, in percent.
    oversize_percent: u32,
    last_oversize: Option<Instant>,
}

impl Pacing {
    /// Bitrate of a version, with no estimate of the link yet.
    pub(crate) fn new(terms: VersionTerms) -> Self {
        Self {
            terms,
            room_kbps: None,
            oversize_percent: 100,
            last_oversize: None,
        }
    }

    /// Quality chosen (F456) and server's limits (`video_limits_changed`), as
    /// they are now.
    pub(crate) fn follow(&mut self, terms: VersionTerms) {
        self.terms = terms;
    }

    /// What the link leaves to this version, in kbit/s; `None` while it has no
    /// estimate, that of a lost session included.
    pub(crate) fn set_room(&mut self, kbps: Option<u32>) {
        self.room_kbps = kbps;
    }

    /// Bitrate and pace to request from the encoder at `now`.
    pub(crate) fn target(&mut self, now: Instant) -> EncoderTarget {
        if self
            .last_oversize
            .is_some_and(|at| now.saturating_duration_since(at) >= OVERSIZE_RECOVERY)
        {
            self.oversize_percent = 100;
            self.last_oversize = None;
        }
        let link = self.room_kbps.unwrap_or(u32::MAX);
        let allowed = self.terms.room_kbps().min(link);
        let aim = self.terms.aim;
        let (wanted, peak) = (aim.bitrate_kbps, aim.max_bitrate_kbps);
        // A key frame that is too big reduces the bitrate actually requested,
        // even under the ceiling.
        let bitrate_kbps =
            (wanted.min(allowed) * self.oversize_percent / 100).max(MIN_BITRATE_KBPS);
        let max_bitrate_kbps = (peak.min(allowed) * self.oversize_percent / 100).max(bitrate_kbps);
        // Under half of the target bitrate, the frames per second drop
        // by as much, never the resolution.
        let full = aim.frame_rate;
        let frame_rate = (u64::from(full) * u64::from(bitrate_kbps) * 2 / u64::from(wanted))
            .clamp(u64::from(MIN_FRAME_RATE), u64::from(full)) as u32;
        EncoderTarget {
            bitrate_kbps,
            max_bitrate_kbps,
            frame_rate,
        }
    }

    /// Maximum size of a key frame: half a second of ceiling.
    pub(crate) fn keyframe_budget(&self) -> usize {
        self.second_of_cap() / 2
    }

    /// Decides the fate of an encoded key frame of `bytes` bytes encoded at `now`.
    pub(crate) fn judge_keyframe(&mut self, bytes: usize, now: Instant) -> KeyframeVerdict {
        let verdict = if bytes <= self.keyframe_budget() {
            KeyframeVerdict::Send
        } else if bytes <= self.second_of_cap() {
            KeyframeVerdict::SendAndSlowDown
        } else if self.oversize_percent <= OVERSIZE_FLOOR_PERCENT {
            KeyframeVerdict::Unsendable
        } else {
            KeyframeVerdict::Drop
        };
        if verdict != KeyframeVerdict::Send {
            self.oversize_percent =
                (self.oversize_percent * OVERSIZE_STEP_PERCENT / 100).max(OVERSIZE_FLOOR_PERCENT);
            self.last_oversize = Some(now);
        }
        verdict
    }

    /// Bytes of one second of ceiling.
    fn second_of_cap(&self) -> usize {
        self.terms.cap_kbps as usize * 1000 / 8
    }
}

/// Sorting of captured images according to the target pace: a source can deliver
/// more images than the encoder must receive (weak network).
#[derive(Debug, Clone, Default)]
pub(crate) struct FrameGate {
    next: Option<Duration>,
}

impl FrameGate {
    /// Instant from which the next image is encoded.
    pub(crate) fn opens(&self, frame_rate: u32) -> Duration {
        let interval = Duration::from_secs(1) / frame_rate.max(1);
        self.next
            .map_or(Duration::ZERO, |next| next.saturating_sub(interval / 4))
    }

    /// Is the image captured at `timestamp` to be encoded at pace
    /// `frame_rate`? An image that arrives a little early passes (capture
    /// jitter): the average pace is kept, without drifting.
    pub(crate) fn admit(&mut self, timestamp: Duration, frame_rate: u32) -> bool {
        let interval = Duration::from_secs(1) / frame_rate.max(1);
        let slack = interval / 4;
        match self.next {
            Some(next) if timestamp + slack < next => false,
            Some(next) if timestamp < next + interval => {
                self.next = Some(next + interval);
                true
            }
            // First image, or lagging by at least one image: we start again
            // from this one.
            _ => {
                self.next = Some(timestamp + interval);
                true
            }
        }
    }
}

#[cfg(test)]
mod tests;
