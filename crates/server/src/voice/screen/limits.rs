//! The server does not believe the client (F474): size, pace and bitrate of a
//! version of a video, judged on what its frames contain. Pure logic.
//!
//! - **Size**: every SPS is read. A frame that announces too large a size, an
//!   unreadable one, or a key frame whose size nobody knows, is refused; so
//!   is all that follows a size that is no longer allowed.
//! - **Pace and bitrate**: held on average, with one second in advance at
//!   most. The pace has 10% of margin: the key frames that viewers ask for
//!   come in addition to the normal pace of an honest client.
//! - **Limit lowered**: the size and the pace leave a delay to the client,
//!   which has to set itself; the bitrate applies at once.
//!
//! A refused frame is a gap like any other (`relay`): the viewers wait for the
//! next key frame, itself judged. Nothing else is needed for a video to
//! resume at the first one that complies.

use std::time::{Duration, Instant};

use disvoice_protocol::h264::MACROBLOCK;
use disvoice_protocol::{
    LIGHT_FRAME_RATE, LIGHT_SHARE_MAX_KBPS, LIGHT_SHARE_SIZE, LIGHT_WEBCAM_MAX_KBPS,
    LIGHT_WEBCAM_SIZE, VideoKind, VideoLimits, VideoVersion, WEBCAM_FRAME_RATE,
};

use super::budget::VideoBudget;
use super::inspect::{Contents, FrameKind, PictureSize, largest};
use crate::throttle::{Throttle, ThrottlePolicy};

/// Delay left to a client to go below a lowered size or pace.
pub(crate) const GRACE: Duration = Duration::from_secs(2);

/// Why a frame is not relayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Refusal {
    /// An SPS or a slice cannot be read.
    #[error("unreadable stream")]
    Unreadable,
    /// Key frame without a known SPS.
    #[error("unknown picture size")]
    UnknownSize,
    /// Larger than the definition allowed.
    #[error("picture too large")]
    TooLarge,
    /// More pictures per second than allowed.
    #[error("too many pictures")]
    TooFast,
    /// More bytes per second than allowed.
    #[error("bitrate too high")]
    TooHeavy,
}

/// What a version of a video may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rules {
    /// Box in which the picture fits.
    pub(crate) definition: (u32, u32),
    /// Pictures per second, without the margin.
    pub(crate) frame_rate: u32,
    /// Bitrate, in kbit/s.
    pub(crate) kbps: u32,
}

impl Rules {
    /// Those of a version of a video of this kind.
    pub(crate) fn of(limits: &VideoLimits, kind: VideoKind, version: VideoVersion) -> Self {
        match kind {
            VideoKind::Share => Self::share(limits, version),
            VideoKind::Webcam => Self::webcam(limits, version),
        }
    }

    /// Those of a share. The light version is fixed; its bitrate gives way to
    /// that of the admin if it is lower.
    fn share(limits: &VideoLimits, version: VideoVersion) -> Self {
        let kbps = limits.share_bitrate.kbps();
        match version {
            VideoVersion::Full => Self {
                definition: limits.share_definition.get().size(),
                frame_rate: limits.share_frame_rate.fps(),
                kbps,
            },
            VideoVersion::Light => Self {
                definition: LIGHT_SHARE_SIZE,
                frame_rate: LIGHT_FRAME_RATE,
                kbps: kbps.min(LIGHT_SHARE_MAX_KBPS),
            },
        }
    }

    /// Those of a webcam (F472, F473), whose pace is fixed, like the light
    /// version: that of the admin never goes below its bitrate.
    fn webcam(limits: &VideoLimits, version: VideoVersion) -> Self {
        match version {
            VideoVersion::Full => Self {
                definition: limits.webcam_definition.get().size(),
                frame_rate: WEBCAM_FRAME_RATE,
                // At most 6,000 by construction.
                kbps: limits.webcam_bitrate.get() as u32,
            },
            VideoVersion::Light => Self {
                definition: LIGHT_WEBCAM_SIZE,
                frame_rate: LIGHT_FRAME_RATE,
                kbps: LIGHT_WEBCAM_MAX_KBPS,
            },
        }
    }
}

/// Does this size fit in the definition? The coded one goes up to the next
/// whole macroblock.
fn fits(size: PictureSize, definition: (u32, u32)) -> bool {
    let within = |(width, height), limit: (u32, u32)| width <= limit.0 && height <= limit.1;
    let whole = |side: u32| side.next_multiple_of(MACROBLOCK);
    within(size.shown, definition) && within(size.coded, (whole(definition.0), whole(definition.1)))
}

/// Pace allowed, with its margin of 10%.
fn pace(frame_rate: u32, now: Instant) -> Throttle {
    let per_second = (frame_rate * 11).div_ceil(10);
    let policy = ThrottlePolicy {
        burst: per_second,
        per_second,
    };
    Throttle::new(policy, now)
}

/// Judge of a version of a video.
#[derive(Debug)]
pub(crate) struct Gate {
    rules: Rules,
    /// Definitions and paces of before, still tolerated until these instants.
    former: Vec<(Rules, Instant)>,
    /// Pictures, at the pace of `paced`.
    pictures: Throttle,
    paced: u32,
    bytes: VideoBudget,
    /// Largest size the pictures have had since the last key frame relayed:
    /// those that follow may have it too.
    current: Option<PictureSize>,
    /// Largest size ever relayed in an SPS: a viewer may still know it.
    known: Option<PictureSize>,
}

impl Gate {
    /// Nothing relayed yet; one second in advance.
    pub(crate) fn new(rules: Rules, now: Instant) -> Self {
        Self {
            rules,
            former: Vec::new(),
            pictures: pace(rules.frame_rate, now),
            paced: rules.frame_rate,
            bytes: VideoBudget::new(rules.kbps, now),
            current: None,
            known: None,
        }
    }

    /// Bitrate allowed, in kbit/s.
    pub(crate) fn kbps(&self) -> u32 {
        self.rules.kbps
    }

    /// New rules, applied live. A new bitrate starts again with a full second
    /// in advance.
    pub(crate) fn set_rules(&mut self, rules: Rules, now: Instant) {
        if rules == self.rules {
            return;
        }
        let former = std::mem::replace(&mut self.rules, rules);
        self.former.retain(|(_, end)| *end > now);
        self.former.push((former, now + GRACE));
        if rules.kbps != former.kbps {
            self.bytes = VideoBudget::new(rules.kbps, now);
        }
    }

    /// Accepts a frame of `bytes` bytes received at `now`, about to be
    /// relayed. Refused, it counts for nothing.
    pub(crate) fn admit(
        &mut self,
        frame: &Contents,
        bytes: usize,
        now: Instant,
    ) -> Result<(), Refusal> {
        let (definition, frame_rate) = self.tolerated(now);
        let size = self.size_of(frame)?;
        if !fits(size, definition) {
            return Err(Refusal::TooLarge);
        }
        if frame_rate != self.paced {
            self.pictures = pace(frame_rate, now);
            self.paced = frame_rate;
        }
        if !self.pictures.fits(now, frame.pictures) {
            return Err(Refusal::TooFast);
        }
        if !self.bytes.admit(bytes, now) {
            return Err(Refusal::TooHeavy);
        }
        self.pictures.charge(now, frame.pictures);
        self.current = Some(size);
        self.known = match (self.known, frame.announced) {
            (Some(known), Some(new)) => Some(known.max(new)),
            (known, new) => known.or(new),
        };
        Ok(())
    }

    /// Counts a relayed sound frame, without ever refusing it.
    pub(crate) fn charge(&mut self, bytes: usize, now: Instant) {
        self.bytes.charge(bytes, now);
    }

    /// Definition and pace in force at `now`: the widest of those tolerated.
    fn tolerated(&mut self, now: Instant) -> ((u32, u32), u32) {
        self.former.retain(|(_, end)| *end > now);
        let current = (self.rules.definition, self.rules.frame_rate);
        self.former
            .iter()
            .fold(current, |(definition, frame_rate), (former, _)| {
                (
                    largest(definition, former.definition),
                    frame_rate.max(former.frame_rate),
                )
            })
    }

    /// Largest size the pictures of this frame can have.
    fn size_of(&self, frame: &Contents) -> Result<PictureSize, Refusal> {
        if frame.unreadable {
            return Err(Refusal::Unreadable);
        }
        let size = match frame.kind {
            FrameKind::Delta => self.current,
            FrameKind::KeyWithSize => frame.announced,
            FrameKind::KeyWithoutSize => self.known,
        };
        // What an SPS announces holds from then on, wherever it is.
        let size = size.ok_or(Refusal::UnknownSize)?;
        Ok(frame.announced.map_or(size, |new| new.max(size)))
    }
}

#[cfg(test)]
mod tests;
