//! State of a viewer: their slots, what each receives and waits for.

use std::time::Instant;

use disvoice_protocol::{UserId, VideoSlot, VideoVersion, VideoView, ViewMark};

use super::super::estimate::Estimates;
use super::super::fit::{Desired, Fit, Served};
use super::super::keyframe::LossLimiter;
use crate::voice::views::{LoweredView, VideoId, wanted_version};

/// Where to relay a frame: this slot of this viewer, under this mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) viewer: UserId,
    pub(crate) slot: VideoSlot,
    pub(crate) mark: ViewMark,
}

/// What a slot does with a picture of its video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fate {
    /// Relays it.
    Relayed,
    /// Waits for a key frame of this version.
    Waiting,
    /// Receives another version.
    Ignored,
}

/// A view being served.
#[derive(Debug, Clone, Copy)]
pub(super) struct Slot {
    pub(super) view: VideoView,
    /// What it is to receive: all that the view asks for, or less on a slow
    /// link (F487).
    served: Served,
    /// Version relayed without a gap since a key frame: the wanted one, or
    /// the previous one until the key frame of the wanted one.
    serving: Option<VideoVersion>,
    /// Received a first picture: the sound goes with the view from then on,
    /// whatever happens to the picture.
    started: bool,
    /// `serving` and `started` before the last key frame relayed.
    before_keyframe: (Option<VideoVersion>, bool),
    /// Lost a picture on its own way, and waits for its key frame.
    lost: bool,
    /// Last round of losses in which it obtained one.
    granted: Option<Instant>,
}

impl Slot {
    fn new(view: VideoView) -> Self {
        Self {
            view,
            served: Served::asked(&view),
            serving: None,
            started: false,
            before_keyframe: (None, false),
            lost: false,
            granted: None,
        }
    }

    /// Same video under the same mark: what is received goes on.
    fn continues(&self, view: &VideoView) -> bool {
        self.view.slot == view.slot
            && self.view.mark == view.mark
            && VideoId::of(&self.view) == VideoId::of(view)
            && wanted_version(view).is_some()
    }

    /// Receives this from now on. The mark stays; another version starts from
    /// its key frame, a cut picture stops at once. Returns whether the version
    /// changed.
    pub(super) fn serve(&mut self, served: Served) -> bool {
        let before = std::mem::replace(&mut self.served, served);
        if served.version.is_none() {
            self.interrupt();
        }
        before.version != served.version
    }

    /// What it receives, if it is less than what the view asks for.
    pub(super) fn lowered(&self) -> Option<LoweredView> {
        (self.served != Served::asked(&self.view)).then_some(LoweredView {
            slot: self.view.slot,
            mark: self.view.mark,
            version: self.served.version,
            sound: self.served.sound,
        })
    }

    pub(super) fn serving(&self) -> Option<VideoVersion> {
        self.serving
    }

    /// Version whose cap counts the sound it hears: the one it receives, or,
    /// between two pictures, the one it waits for.
    pub(super) fn sounds_with(&self) -> Option<VideoVersion> {
        self.serving
            .or_else(|| self.awaited().filter(|_| self.started))
    }

    /// Version whose key frame is missing.
    pub(super) fn awaited(&self) -> Option<VideoVersion> {
        self.served
            .version
            .filter(|wanted| self.serving != Some(*wanted))
    }

    pub(super) fn fate(&self, version: VideoVersion, keyframe: bool) -> Fate {
        if self.serving == Some(version) {
            Fate::Relayed
        } else if self.awaited() != Some(version) {
            Fate::Ignored
        } else if keyframe {
            Fate::Relayed
        } else {
            Fate::Waiting
        }
    }

    /// A key frame of this version was relayed: it replaces the previous one.
    pub(super) fn keyframe_relayed(&mut self, version: VideoVersion) {
        self.before_keyframe = (self.serving, self.started);
        self.serving = Some(version);
        self.started = true;
        self.lost = false;
    }

    /// The picture just relayed, a key frame or not, did not leave: a key
    /// frame that would have replaced another version leaves it in place, any
    /// other one is a gap.
    pub(super) fn undelivered(&mut self, keyframe: bool) {
        if keyframe && self.before_keyframe.0 != self.serving {
            (self.serving, self.started) = self.before_keyframe;
        } else {
            self.interrupt();
        }
    }

    /// What follows cannot be decoded: waits for a key frame.
    pub(super) fn interrupt(&mut self) {
        self.serving = None;
        self.lost = false;
    }

    /// Version whose key frame is to be asked for a loss. A slot that waits
    /// for one already asked for it.
    fn lost_version(&self) -> Option<VideoVersion> {
        self.serving
            .filter(|_| self.lost && self.awaited().is_none())
    }

    /// Its tracks start from nothing: neither picture nor sound before a key
    /// frame.
    pub(super) fn restart(&mut self) {
        *self = Self {
            served: self.served,
            ..Self::new(self.view)
        };
    }

    /// Does it receive the sound of the share? One whose picture is cut has no
    /// key frame to wait for.
    pub(super) fn hears(&self) -> bool {
        self.served.sound && (self.started || self.served.version.is_none())
    }

    pub(super) fn target(&self, viewer: UserId) -> Target {
        Target {
            viewer,
            slot: self.view.slot,
            mark: self.view.mark,
        }
    }
}

/// A viewer and everything they watch.
#[derive(Debug, Default)]
pub(super) struct Viewer {
    pub(super) slots: Vec<Slot>,
    pub(super) losses: LossLimiter,
    pub(super) fit: Fit,
    /// Estimates of their link; none without a session.
    pub(super) estimates: Estimates,
    /// Bitrates their session was told to look for.
    pub(super) desired: Option<Desired>,
    /// Last lowered views told.
    pub(super) told: Vec<LoweredView>,
}

impl Viewer {
    /// Replaces the list; a view that did not change video goes on.
    pub(super) fn set_views(&mut self, views: &[VideoView]) {
        let previous = std::mem::take(&mut self.slots);
        self.slots = views
            .iter()
            .map(
                |view| match previous.iter().find(|slot| slot.continues(view)) {
                    Some(slot) => Slot {
                        view: *view,
                        ..*slot
                    },
                    None => Slot::new(*view),
                },
            )
            .collect();
    }

    pub(super) fn slot(&self, video: VideoId) -> Option<&Slot> {
        self.slots
            .iter()
            .find(|slot| VideoId::of(&slot.view) == video)
    }

    pub(super) fn slot_mut(&mut self, video: VideoId) -> Option<&mut Slot> {
        self.slots
            .iter_mut()
            .find(|slot| VideoId::of(&slot.view) == video)
    }

    pub(super) fn at_mut(&mut self, index: VideoSlot) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|slot| slot.view.slot == index)
    }

    /// Notes a picture lost on the way to this slot; the video whose key
    /// frame is asked at once, if the slot was already waiting for it.
    pub(super) fn picture_lost(&mut self, index: VideoSlot) -> Option<(VideoId, VideoVersion)> {
        let slot = self.at_mut(index)?;
        match slot.awaited() {
            Some(version) => Some((VideoId::of(&slot.view), version)),
            None => {
                slot.lost = slot.serving.is_some();
                None
            }
        }
    }

    /// Versions whose losses obtain a key frame at `now`: one per video and
    /// per round. The others keep waiting.
    pub(super) fn granted_losses(
        &mut self,
        now: Instant,
    ) -> impl Iterator<Item = (VideoId, VideoVersion)> + '_ {
        let round = if self.has_lost() {
            self.losses.round(now)
        } else {
            None
        };
        self.slots.iter_mut().filter_map(move |slot| {
            let version = slot.lost_version()?;
            if round.is_none() || slot.granted == round {
                return None;
            }
            slot.granted = round;
            slot.lost = false;
            Some((VideoId::of(&slot.view), version))
        })
    }

    pub(super) fn has_lost(&self) -> bool {
        self.slots.iter().any(|slot| slot.lost_version().is_some())
    }
}
