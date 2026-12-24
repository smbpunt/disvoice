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

use disvoice_protocol::{VideoBitrate, VideoVersion, WantedVersions};

use super::frame::FrameSize;

/// Bitrate of the share sound, counted by the server in the same ceiling.
const SHARE_AUDIO_KBPS: u32 = 128;

/// Share of the ceiling (sound deducted) left to the encoder: its regulation
/// sometimes overshoots the target.
const CAP_HEADROOM_PERCENT: u32 = 85;

/// Share of the bandwidth estimate left to the image: the estimate
/// also counts sound, RTP headers and retransmissions.
const ESTIMATE_SHARE_PERCENT: u32 = 85;

/// Bitrate looked for on the link to carry the light version of a share and
/// its sound, headers included, in kbit/s (T164).
const LIGHT_DESIRED_KBPS: u32 = 1_000;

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

/// Bandwidth estimate retained at most, in kbit/s (1 Gbit/s):
/// well beyond the highest server ceiling (20,000 kbit/s), it bounds
/// a value coming from the network before any computation.
const MAX_ESTIMATE_KBPS: u32 = 1_000_000;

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

    /// Target bitrate and peak bitrate, in kbit/s: 4 and 6 Mbit/s at 30
    /// frames per second, 6 and 8 at 60.
    fn bitrates(self) -> (u32, u32) {
        match self {
            Self::Standard => (4_000, 6_000),
            Self::Fluid => (6_000, 8_000),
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

/// Bitrate of an outgoing share.
#[derive(Debug, Clone)]
pub(crate) struct Pacing {
    smoothness: Smoothness,
    cap: VideoBitrate,
    estimate_kbps: Option<u32>,
    /// Bitrate allowed after too-big key frames, in percent.
    oversize_percent: u32,
    last_oversize: Option<Instant>,
}

impl Pacing {
    /// Bitrate of a share at pace `smoothness`, under the server's ceiling `cap`,
    /// with no estimate yet.
    pub(crate) fn new(smoothness: Smoothness, cap: VideoBitrate) -> Self {
        Self {
            smoothness,
            cap,
            estimate_kbps: None,
            oversize_percent: 100,
            last_oversize: None,
        }
    }

    /// New server ceiling (`video_limits_changed`).
    pub(crate) fn set_cap(&mut self, cap: VideoBitrate) {
        self.cap = cap;
    }

    /// Estimate of the session's upstream bandwidth, in kbit/s,
    /// bounded: it comes from the network.
    pub(crate) fn set_estimate(&mut self, kbps: u32) {
        self.estimate_kbps = Some(kbps.min(MAX_ESTIMATE_KBPS));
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
        let (wanted, peak) = self.smoothness.bitrates();
        let cap = room_under(self.cap);
        let estimate = self.estimate_kbps.map_or(u32::MAX, |estimate| {
            (estimate * ESTIMATE_SHARE_PERCENT / 100).saturating_sub(SHARE_AUDIO_KBPS)
        });
        let allowed = cap.min(estimate);
        // A key frame that is too big reduces the bitrate actually requested,
        // even under the ceiling.
        let bitrate_kbps =
            (wanted.min(allowed) * self.oversize_percent / 100).max(MIN_BITRATE_KBPS);
        let max_bitrate_kbps = (peak.min(allowed) * self.oversize_percent / 100).max(bitrate_kbps);
        // Under half of the target bitrate, the frames per second drop
        // by as much, never the resolution.
        let full = self.smoothness.frame_rate();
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
        self.cap.kbps() as usize * 1000 / 8
    }
}

/// What the server's ceiling leaves to the encoder, in kbit/s.
fn room_under(cap: VideoBitrate) -> u32 {
    cap.kbps().saturating_sub(SHARE_AUDIO_KBPS) * CAP_HEADROOM_PERCENT / 100
}

/// Bitrate the link must carry for these versions of a share to go out at
/// their target bitrate, in kbit/s; 0 when nobody watches it.
pub(crate) fn desired_kbps(
    smoothness: Smoothness,
    cap: VideoBitrate,
    versions: &WantedVersions,
) -> u32 {
    let desired = |version: &VideoVersion| match version {
        VideoVersion::Light => LIGHT_DESIRED_KBPS,
        // The estimate from which `Pacing::target` gives the full average
        // bitrate; the peaks may stay limited.
        VideoVersion::Full => {
            let (target, _) = smoothness.bitrates();
            let sent = target.min(room_under(cap)) + SHARE_AUDIO_KBPS;
            (sent * 100).div_ceil(ESTIMATE_SHARE_PERCENT)
        }
    };
    versions.as_slice().iter().map(desired).sum()
}

/// Sorting of captured images according to the target pace: a source can deliver
/// more images than the encoder must receive (weak network).
#[derive(Debug, Clone, Default)]
pub(crate) struct FrameGate {
    next: Option<Duration>,
}

impl FrameGate {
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
