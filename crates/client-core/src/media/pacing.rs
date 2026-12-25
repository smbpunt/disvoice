//! Bitrate and pacing of an outgoing share (F121, F125), pure logic: according to the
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

use disvoice_protocol::{LIGHT_FRAME_RATE, LIGHT_SHARE_MAX_KBPS, VideoBitrate, VideoVersion};

use super::frame::FrameSize;

pub(crate) mod split;

/// Bitrate of the share sound, counted by the server in the same ceiling.
const SHARE_AUDIO_KBPS: u32 = 128;

/// Share of the ceiling (sound deducted) left to the encoder: its regulation
/// sometimes overshoots the target.
const CAP_HEADROOM_PERCENT: u32 = 85;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Smoothness {
    /// 30 frames per second, by default.
    #[default]
    Standard,
    /// "Smooth": 60 frames per second, with a hardware encoder.
    Fluid,
}

impl Smoothness {
    /// Frames per second targeted.
    pub fn frame_rate(self) -> u32 {
        match self {
            Self::Standard => 30,
            Self::Fluid => 60,
        }
    }

    /// 4 Mbit/s targeted and 6 at most at 30 frames per second, 6 and 8 at
    /// 60.
    fn aim(self) -> EncoderTarget {
        let (bitrate_kbps, max_bitrate_kbps) = match self {
            Self::Standard => (4_000, 6_000),
            Self::Fluid => (6_000, 8_000),
        };
        EncoderTarget {
            bitrate_kbps,
            max_bitrate_kbps,
            frame_rate: self.frame_rate(),
        }
    }
}

/// Share resolution (F121).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Definition {
    /// Up to 1080p, by default.
    #[default]
    FullHd,
    /// "Source": up to 1440p.
    Source,
}

impl Definition {
    /// Maximum size of the captured images.
    pub fn max_size(self) -> FrameSize {
        match self {
            Self::FullHd => FrameSize::FULL_HD,
            Self::Source => FrameSize::QUAD_HD,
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

/// What the light version of a share aims at, whatever the quality chosen
/// (F468).
const LIGHT_AIM: EncoderTarget = EncoderTarget {
    bitrate_kbps: 800,
    max_bitrate_kbps: LIGHT_SHARE_MAX_KBPS,
    frame_rate: LIGHT_FRAME_RATE,
};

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

/// Bitrate of a version of an outgoing share.
#[derive(Debug, Clone)]
pub(crate) struct Pacing {
    version: VideoVersion,
    /// What it is encoded at when nothing limits it.
    aim: EncoderTarget,
    /// Server's ceiling for this version, in kbit/s.
    cap_kbps: u32,
    /// What the link leaves to this version, in kbit/s ([`split::room`]).
    room_kbps: Option<u32>,
    /// Bitrate allowed after too-big key frames, in percent.
    oversize_percent: u32,
    last_oversize: Option<Instant>,
}

impl Pacing {
    /// Bitrate of `version` of a share at pace `smoothness`, under the
    /// server's ceiling `cap`, with no estimate of the link yet.
    pub(crate) fn new(version: VideoVersion, smoothness: Smoothness, cap: VideoBitrate) -> Self {
        let mut pacing = Self {
            version,
            aim: LIGHT_AIM,
            cap_kbps: 0,
            room_kbps: None,
            oversize_percent: 100,
            last_oversize: None,
        };
        pacing.follow(smoothness, cap);
        pacing
    }

    /// Quality chosen (F456) and server's ceiling (`video_limits_changed`), as
    /// they are now. The light version has its own pace, and a ceiling of its
    /// own under the server's.
    pub(crate) fn follow(&mut self, smoothness: Smoothness, cap: VideoBitrate) {
        (self.aim, self.cap_kbps) = match self.version {
            VideoVersion::Full => (smoothness.aim(), cap.kbps()),
            VideoVersion::Light => (LIGHT_AIM, cap.kbps().min(LIGHT_SHARE_MAX_KBPS)),
        };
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
        let allowed = room_under(self.cap_kbps).min(self.room_kbps.unwrap_or(u32::MAX));
        let (wanted, peak) = (self.aim.bitrate_kbps, self.aim.max_bitrate_kbps);
        // A key frame that is too big reduces the bitrate actually requested,
        // even under the ceiling.
        let bitrate_kbps =
            (wanted.min(allowed) * self.oversize_percent / 100).max(MIN_BITRATE_KBPS);
        let max_bitrate_kbps = (peak.min(allowed) * self.oversize_percent / 100).max(bitrate_kbps);
        // Under half of the target bitrate, the frames per second drop
        // by as much, never the resolution.
        let full = self.aim.frame_rate;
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
        self.cap_kbps as usize * 1000 / 8
    }
}

/// What a ceiling of `cap_kbps` leaves to the encoder, in kbit/s.
fn room_under(cap_kbps: u32) -> u32 {
    cap_kbps.saturating_sub(SHARE_AUDIO_KBPS) * CAP_HEADROOM_PERCENT / 100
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
