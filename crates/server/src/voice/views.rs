//! Views of `set_video_views` (F461, F465, F468): which list is accepted,
//! who watches what, and the versions each video is asked in. Pure logic.

use std::collections::HashMap;

use disvoice_protocol::{
    ErrorCode, ServedView, UserId, VideoKind, VideoSlot, VideoVersion, VideoView, VideoViews,
    ViewAudio, ViewMark, ViewVersion,
};

/// A video: whose, and which one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct VideoId {
    /// Who sends it.
    pub(crate) user: UserId,
    /// Their share or their webcam.
    pub(crate) kind: VideoKind,
}

impl VideoId {
    /// The share of `user`.
    pub(crate) fn share(user: UserId) -> Self {
        Self {
            user,
            kind: VideoKind::Share,
        }
    }

    /// The webcam of `user`.
    pub(crate) fn webcam(user: UserId) -> Self {
        Self {
            user,
            kind: VideoKind::Webcam,
        }
    }

    /// All that `user` can send.
    pub(crate) fn all_of(user: UserId) -> [Self; 2] {
        [Self::share(user), Self::webcam(user)]
    }

    /// The video that this view shows.
    pub(crate) fn of(view: &VideoView) -> Self {
        Self {
            user: view.user_id,
            kind: view.kind,
        }
    }
}

/// Version relayed to this view; `None`: it is paused.
pub(crate) fn wanted_version(view: &VideoView) -> Option<VideoVersion> {
    match view.version {
        ViewVersion::Full => Some(VideoVersion::Full),
        ViewVersion::Light => Some(VideoVersion::Light),
        ViewVersion::Paused => None,
    }
}

/// A view of which its viewer receives less than they ask, their link being
/// too slow (F487).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LoweredView {
    pub(crate) slot: VideoSlot,
    pub(crate) mark: ViewMark,
    /// Version of the picture; `None`: cut.
    pub(crate) version: Option<VideoVersion>,
    /// Is the sound still received, if the share has one?
    pub(crate) sound: bool,
}

impl LoweredView {
    /// What its viewer is told.
    pub(crate) fn served(&self) -> ServedView {
        ServedView {
            slot: self.slot,
            mark: self.mark,
            version: match self.version {
                Some(VideoVersion::Full) => ViewVersion::Full,
                Some(VideoVersion::Light) => ViewVersion::Light,
                None => ViewVersion::Paused,
            },
        }
    }

    /// Version its sender must send for it. The sound of a share leaves its
    /// sender only along with a version: the light one, for a sound alone.
    fn needs(&self) -> Option<VideoVersion> {
        self.version
            .or_else(|| self.sound.then_some(VideoVersion::Light))
    }
}

/// All the lowered views of a viewer; empty: everything is served as asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ViewsLowered {
    pub(crate) viewer: UserId,
    pub(crate) lowered: Vec<LoweredView>,
}

/// Can `viewer` send this list? Refused with `invalid_state`: their own
/// video, a slot or a video twice, a kind that is not that of the slot, a
/// sound that does not exist. Whether the videos are there is not judged.
pub(crate) fn check(viewer: UserId, views: &VideoViews) -> Result<(), ErrorCode> {
    let views = views.as_slice();
    let allowed = views.iter().enumerate().all(|(index, view)| {
        let repeated = views[..index]
            .iter()
            .any(|other| other.slot == view.slot || VideoId::of(other) == VideoId::of(view));
        !repeated && view.user_id != viewer && view.slot.kind() == view.kind && sound_exists(view)
    });
    if allowed {
        Ok(())
    } else {
        Err(ErrorCode::InvalidState)
    }
}

/// Only a share that is not paused has a sound to give.
fn sound_exists(view: &VideoView) -> bool {
    match (view.audio, view.kind) {
        (ViewAudio::Off, VideoKind::Share | VideoKind::Webcam) => true,
        (ViewAudio::On, VideoKind::Share) => wanted_version(view).is_some(),
        (ViewAudio::On, VideoKind::Webcam) => false,
    }
}

/// Lists accepted from the viewers in voice, without the absent videos.
#[derive(Debug, Default)]
pub(crate) struct Views {
    lists: HashMap<UserId, Vec<VideoView>>,
    /// Those lowered by the screen tasks (F487), as they last told.
    lowered: HashMap<UserId, Vec<LoweredView>>,
}

impl Views {
    /// `viewer` now watches this, and nothing else.
    pub(crate) fn set(&mut self, viewer: UserId, views: Vec<VideoView>) {
        if views.is_empty() {
            self.lists.remove(&viewer);
        } else {
            self.lists.insert(viewer, views);
        }
    }

    /// This viewer receives less than they ask, or everything again.
    pub(crate) fn lower(&mut self, ViewsLowered { viewer, lowered }: ViewsLowered) {
        if lowered.is_empty() {
            self.lowered.remove(&viewer);
        } else {
            self.lowered.insert(viewer, lowered);
        }
    }

    /// `viewer` leaves voice: they watch nothing any more.
    pub(crate) fn left(&mut self, viewer: UserId) {
        self.lists.remove(&viewer);
        self.lowered.remove(&viewer);
    }

    /// This video stopped: nobody watches it any more.
    pub(crate) fn stopped(&mut self, video: VideoId) {
        self.lists.retain(|_, views| {
            views.retain(|view| VideoId::of(view) != video);
            !views.is_empty()
        });
    }

    /// Who watches the share of `sharer`, paused views included (F460), by
    /// ascending identifier.
    pub(crate) fn watchers(&self, sharer: UserId) -> Vec<UserId> {
        let share = VideoId::share(sharer);
        let watches = |views: &[VideoView]| views.iter().any(|view| VideoId::of(view) == share);
        let mut watchers: Vec<UserId> = self
            .lists
            .iter()
            .filter(|(_, views)| watches(views))
            .map(|(viewer, _)| *viewer)
            .collect();
        watchers.sort_unstable();
        watchers
    }

    /// Does someone need this version of this video?
    pub(crate) fn asks_for(&self, video: VideoId, version: VideoVersion) -> bool {
        self.lists.iter().any(|(viewer, views)| {
            views.iter().any(|view| {
                VideoId::of(view) == video && self.needed(*viewer, view) == Some(version)
            })
        })
    }

    /// Version that this view needs: the one asked for, or the one it was
    /// lowered to. A lowered view given to another video since has another
    /// mark.
    fn needed(&self, viewer: UserId, view: &VideoView) -> Option<VideoVersion> {
        let asked = wanted_version(view)?;
        let lowered = self.lowered.get(&viewer).into_iter().flatten();
        let mut lowered = lowered.filter(|low| (low.slot, low.mark) == (view.slot, view.mark));
        lowered.next().map_or(Some(asked), LoweredView::needs)
    }
}

#[cfg(test)]
mod tests;
