//! Viewers whose link is too slow (F487): the estimates of their sessions,
//! and what `fit` makes of them, applied to their slots alone. The router
//! takes what is to be told outside: the views lowered or raised again, and
//! the bitrates to look for.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use disvoice_protocol::{ShareAudio, UserId, VideoSlot, VideoVersion};

use super::super::fit::{Ask, Desired, Served};
use super::super::weight::Weight;
use super::Fanout;
use super::flows::Video;
use super::viewer::Viewer;
use crate::voice::views::{LoweredView, VideoId, ViewsLowered};

/// How often the links are looked at again: the bitrates of the videos change
/// without a new estimate, and so does time.
const FIT_INTERVAL: Duration = Duration::from_millis(250);

/// Change of the desired bitrates worth a new probe, in percent.
const DESIRED_STEP_PERCENT: u32 = 10;

/// What the viewers' links call for outside of the relay.
#[derive(Debug, Default)]
pub(crate) struct Adapted {
    /// Viewers whose lowered views changed.
    pub(crate) lowered: Vec<ViewsLowered>,
    /// New bitrates to look for.
    pub(crate) desires: Vec<(UserId, Desired)>,
}

impl Fanout {
    /// New estimate of the link of `user`.
    pub(crate) fn estimated(&mut self, user: UserId, kbps: u32, now: Instant) {
        let viewer = self.viewers.entry(user).or_default();
        viewer.estimates.record(kbps, now);
    }

    /// Looks at the links again at `now`, if it is time.
    pub(crate) fn adapt(&mut self, now: Instant) {
        if self.next_fit.is_some_and(|at| at > now) {
            return;
        }
        self.next_fit = Some(now + FIT_INTERVAL);
        for (id, video) in &mut self.videos {
            video.fade_weights(id.kind, now);
        }
        let watching = self
            .viewers
            .iter()
            .filter(|(_, viewer)| is_followed(viewer));
        let users: Vec<UserId> = watching.map(|(user, _)| *user).collect();
        for user in users {
            for slot in self.fit(user, Some(now)) {
                self.ask_awaited(user, slot);
            }
        }
    }

    /// Next look at the links, if someone's is to be looked at.
    pub(super) fn fit_deadline(&self, now: Instant) -> Option<Instant> {
        let followed = self.viewers.values().any(is_followed);
        followed.then(|| self.next_fit.unwrap_or(now))
    }

    /// What is to be told since the last call.
    pub(crate) fn take_adapted(&mut self) -> Adapted {
        std::mem::take(&mut self.adapted)
    }

    /// Serves `user` what fits in their link: at `now`, or, without an
    /// instant, because their views changed. Returns the slots that change
    /// version.
    pub(super) fn fit(&mut self, user: UserId, now: Option<Instant>) -> Vec<VideoSlot> {
        let Some(viewer) = self.viewers.get_mut(&user) else {
            return Vec::new();
        };
        let asks = asks(viewer, &self.videos);
        if let Some(now) = now {
            viewer.estimates.forget(now);
        }
        let estimate = viewer.estimates.best();
        match (now, estimate) {
            (Some(now), Some(kbps)) => viewer.fit.follow_link(&asks, kbps, now),
            (None, _) | (_, None) => viewer.fit.follow_views(&asks, estimate),
        }
        let mut changed = Vec::new();
        for ask in &asks {
            let served = viewer.fit.served(ask);
            if let Some(slot) = viewer.slot_mut(ask.video)
                && slot.serve(served)
            {
                changed.push(slot.view.slot);
            }
        }
        let lowered = lowered(viewer, &asks);
        if lowered != viewer.told {
            tracing::debug!("user {user}: {} views lowered", lowered.len());
            viewer.told.clone_from(&lowered);
            let viewer = user;
            self.adapted.lowered.push(ViewsLowered { viewer, lowered });
        }
        self.desire(user, Desired::of(&asks));
        changed
    }

    /// Has the session of `user` look for these bitrates, if they differ enough
    /// from those it looks for.
    fn desire(&mut self, user: UserId, new: Desired) {
        let Some(viewer) = self.viewers.get_mut(&user) else {
            return;
        };
        let near = |new: u32, old: u32| new.abs_diff(old) <= old / 100 * DESIRED_STEP_PERCENT;
        let known = viewer
            .desired
            .is_some_and(|old| near(new.asked, old.asked) && near(new.full, old.full));
        if !known {
            viewer.desired = Some(new);
            self.adapted.desires.push((user, new));
        }
    }
}

/// Does this viewer watch something, on a link of which something is known?
fn is_followed(viewer: &Viewer) -> bool {
    viewer.estimates.best().is_some() && !viewer.slots.is_empty()
}

/// Views of `viewer` served in less than `asks`.
fn lowered(viewer: &Viewer, asks: &[Ask]) -> Vec<LoweredView> {
    let has_sound = |video| asks.iter().any(|ask| ask.video == video && ask.has_sound);
    let lowered = viewer.slots.iter().filter_map(|slot| {
        let lowered = slot.lowered()?;
        Some(LoweredView {
            // A silent share has nothing to go on sending for its sound.
            sound: lowered.sound && has_sound(VideoId::of(&slot.view)),
            ..lowered
        })
    });
    lowered.collect()
}

/// Views of `viewer`, by the order in which their videos were turned on.
fn asks(viewer: &Viewer, videos: &HashMap<VideoId, Video>) -> Vec<Ask> {
    let mut asks: Vec<(u64, Ask)> = viewer
        .slots
        .iter()
        .filter_map(|slot| {
            let id = VideoId::of(&slot.view);
            let video = videos.get(&id)?;
            let full = video.weight(id.kind, VideoVersion::Full);
            let light = video.weight(id.kind, VideoVersion::Light);
            let ask = Ask {
                video: id,
                asked: Served::asked(&slot.view),
                has_sound: video.audio == ShareAudio::WithAudio,
                full,
                // Of a still screen, the light version is no heavier.
                light: Weight {
                    usual: light.usual.min(full.likely()),
                    ..light
                },
            };
            Some((video.rank, ask))
        })
        .collect();
    asks.sort_unstable_by_key(|(rank, _)| *rank);
    asks.into_iter().map(|(_, ask)| ask).collect()
}
