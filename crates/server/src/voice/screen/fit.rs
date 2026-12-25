//! What a viewer whose connection is too slow receives in less (F487): pure
//! logic, and the only place of the server that decides it.
//!
//! The videos go down along a ladder, always in the same order, and come back
//! up in the reverse one:
//!
//! 1. the webcams in light version, the last one turned on first;
//! 2. the shares in light version, the last one started first;
//! 3. the webcams cut, the last one turned on first;
//! 4. the pictures of the shares cut, then their sound, which goes last.
//!
//! - The estimate of the link is the best one of the last moments
//!   (`estimate`); a margin of it is left to the voices, which are never
//!   touched.
//! - Down: as soon as what is really served has exceeded it for
//!   [`LOWER_AFTER`].
//! - Up: once a higher step has been affordable without a break for a delay.
//!   A rise that does not hold doubles this delay, so that a link at the edge
//!   of a step does not go back and forth.

use std::time::{Duration, Instant};

use disvoice_protocol::{VideoKind, VideoVersion, VideoView, ViewAudio};

use super::weight::{SOUND_KBPS, Weight};
use crate::voice::views::{VideoId, wanted_version};

/// Share of the estimate that the videos may use.
const MARGIN_PERCENT: u32 = 90;

/// Bitrate to look for on the link, compared to what everything weighs: beyond
/// what the margin takes, otherwise the last step up would never be
/// affordable.
const DESIRED_PERCENT: u32 = 120;

/// Time that an excess lasts before a step down.
const LOWER_AFTER: Duration = Duration::from_millis(500);

/// Time that a step up stays affordable before it is taken.
const RAISE_AFTER: Duration = Duration::from_secs(2);

/// The same at most, after rises that did not hold.
const MAX_RAISE_AFTER: Duration = Duration::from_secs(32);

/// A rise followed by a step down within this time did not hold.
const HELD: Duration = Duration::from_secs(10);

/// What a view receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Served {
    /// Version of its picture; `None`: no picture.
    pub(crate) version: Option<VideoVersion>,
    /// Is its sound received, if the share has one?
    pub(crate) sound: bool,
}

impl Served {
    /// All that `view` asks for.
    pub(crate) fn asked(view: &VideoView) -> Self {
        Self {
            version: wanted_version(view),
            sound: view.audio == ViewAudio::On,
        }
    }
}

/// A view and what it weighs.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ask {
    pub(crate) video: VideoId,
    pub(crate) asked: Served,
    /// The video has a sound to give.
    pub(crate) has_sound: bool,
    pub(crate) full: Weight,
    pub(crate) light: Weight,
}

impl Ask {
    /// Weight of what is served of it.
    fn load(&self, served: Served, weigh: fn(Weight) -> u32) -> u32 {
        let picture = match served.version {
            Some(VideoVersion::Full) => weigh(self.full),
            Some(VideoVersion::Light) => weigh(self.light),
            None => 0,
        };
        let sound = served.sound && self.has_sound;
        picture + if sound { SOUND_KBPS } else { 0 }
    }
}

/// A step down of the ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Lighten(VideoId),
    CutPicture(VideoId),
    CutSound(VideoId),
}

/// Steps down for these views, given in the order in which their videos were
/// turned on.
fn ladder(asks: &[Ask]) -> Vec<Step> {
    let of = |kind| asks.iter().rev().filter(move |ask| ask.video.kind == kind);
    let lighten = |kind| {
        of(kind)
            .filter(|ask| ask.asked.version == Some(VideoVersion::Full))
            .map(|ask| Step::Lighten(ask.video))
    };
    let cut = |kind| {
        of(kind)
            .filter(|ask| ask.asked.version.is_some())
            .map(|ask| Step::CutPicture(ask.video))
    };
    let silence = of(VideoKind::Share)
        .filter(|ask| ask.asked.sound && ask.has_sound)
        .map(|ask| Step::CutSound(ask.video));
    lighten(VideoKind::Webcam)
        .chain(lighten(VideoKind::Share))
        .chain(cut(VideoKind::Webcam))
        .chain(cut(VideoKind::Share))
        .chain(silence)
        .collect()
}

/// What is served of `ask` after these steps down.
fn after(ask: &Ask, steps: &[Step]) -> Served {
    let mut served = ask.asked;
    for step in steps {
        match step {
            Step::Lighten(video) if *video == ask.video => {
                served.version = Some(VideoVersion::Light);
            }
            Step::CutPicture(video) if *video == ask.video => served.version = None,
            Step::CutSound(video) if *video == ask.video => served.sound = false,
            Step::Lighten(_) | Step::CutPicture(_) | Step::CutSound(_) => {}
        }
    }
    served
}

/// Bitrate of the link to look for, in kbit/s: enough to serve all the full
/// versions, those asked light included, so that the estimate is ready when
/// one of them grows.
pub(crate) fn desired_kbps(asks: &[Ask]) -> u32 {
    let full = |ask: &Ask| {
        let served = Served {
            version: ask.asked.version.map(|_| VideoVersion::Full),
            ..ask.asked
        };
        ask.load(served, |weight| weight.likely().max(weight.usual))
    };
    asks.iter().map(full).sum::<u32>() / 100 * DESIRED_PERCENT
}

/// Position of a viewer on their ladder.
#[derive(Debug)]
pub(crate) struct Fit {
    steps: Vec<Step>,
    /// Steps taken, from the top.
    taken: usize,
    /// Start of the excess in progress.
    excess: Option<Instant>,
    /// Since when a higher step is affordable.
    spare: Option<Instant>,
    /// Last rise, until the step down that follows it.
    raised: Option<Instant>,
    /// Current delay before a rise.
    patience: Duration,
}

impl Default for Fit {
    fn default() -> Self {
        Self {
            steps: Vec::new(),
            taken: 0,
            excess: None,
            spare: None,
            raised: None,
            patience: RAISE_AFTER,
        }
    }
}

impl Fit {
    /// What is served of `ask`, one of the views last given.
    pub(crate) fn served(&self, ask: &Ask) -> Served {
        after(ask, &self.steps[..self.taken])
    }

    /// The views are now these, by the order in which their videos were turned
    /// on. What was lowered stays so; on a link known to be short, what
    /// arrives is lowered from the start.
    pub(crate) fn follow_views(&mut self, asks: &[Ask], estimate_kbps: Option<u32>) {
        let steps = ladder(asks);
        if steps == self.steps {
            return;
        }
        let taken = &self.steps[..self.taken];
        let last = steps.iter().rposition(|step| taken.contains(step));
        let short = self.taken > 0;
        self.taken = last.map_or(0, |last| last + 1);
        self.steps = steps;
        (self.excess, self.spare) = (None, None);
        if let Some(kbps) = estimate_kbps.filter(|_| short) {
            self.taken = self.taken.max(self.affordable(asks, kbps));
        }
    }

    /// Looks at `now` at this estimate of the link.
    pub(crate) fn follow_link(&mut self, asks: &[Ask], estimate_kbps: u32, now: Instant) {
        self.follow_views(asks, Some(estimate_kbps));
        let affordable = self.affordable(asks, estimate_kbps);
        if self.load(asks, self.taken, Weight::proven) > budget(estimate_kbps) {
            self.spare = None;
            let since = *self.excess.get_or_insert(now);
            if now.saturating_duration_since(since) >= LOWER_AFTER {
                self.excess = None;
                self.lower(affordable, now);
            }
        } else {
            self.excess = None;
            if affordable >= self.taken {
                self.spare = None;
                return;
            }
            let since = *self.spare.get_or_insert(now);
            if now.saturating_duration_since(since) >= self.patience {
                self.spare = None;
                self.taken = affordable;
                self.raised = Some(now);
            }
        }
    }

    /// Goes down to `taken` steps, if it is lower.
    fn lower(&mut self, taken: usize, now: Instant) {
        if taken <= self.taken {
            return;
        }
        self.taken = taken;
        if let Some(raised) = self.raised.take() {
            let held = now.saturating_duration_since(raised) >= HELD;
            self.patience = if held {
                RAISE_AFTER
            } else {
                (self.patience * 2).min(MAX_RAISE_AFTER)
            };
        }
    }

    /// Fewest steps down that fit in this estimate; all of them if none does.
    fn affordable(&self, asks: &[Ask], estimate_kbps: u32) -> usize {
        (0..self.steps.len())
            .find(|taken| self.load(asks, *taken, Weight::likely) <= budget(estimate_kbps))
            .unwrap_or(self.steps.len())
    }

    fn load(&self, asks: &[Ask], taken: usize, weigh: fn(Weight) -> u32) -> u32 {
        let steps = &self.steps[..taken];
        asks.iter()
            .map(|ask| ask.load(after(ask, steps), weigh))
            .sum()
    }
}

/// What the videos may weigh on a link of this estimate, in kbit/s.
fn budget(estimate_kbps: u32) -> u32 {
    estimate_kbps / 100 * MARGIN_PERCENT
}

#[cfg(test)]
mod tests;
