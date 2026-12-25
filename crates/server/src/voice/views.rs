//! Views of `set_video_views` (F461, F465, F468): which list is accepted,
//! who watches what, and the versions each video is asked in. Pure logic.

use std::collections::HashMap;

use disvoice_protocol::{
    ErrorCode, UserId, VideoKind, VideoVersion, VideoView, VideoViews, ViewAudio, ViewVersion,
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

    /// `viewer` leaves voice: they watch nothing any more.
    pub(crate) fn left(&mut self, viewer: UserId) {
        self.lists.remove(&viewer);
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

    /// Does someone ask for this version of this video?
    pub(crate) fn asks_for(&self, video: VideoId, version: VideoVersion) -> bool {
        self.lists
            .values()
            .flatten()
            .any(|view| VideoId::of(view) == video && wanted_version(view) == Some(version))
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{VideoSlot, ViewMark};

    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn slot(index: u64) -> VideoSlot {
        VideoSlot::new(index).unwrap()
    }

    /// Full view of the share of user 1, on the first slot.
    fn full() -> VideoView {
        VideoView {
            slot: VideoSlot::FIRST,
            mark: ViewMark(200),
            user_id: user(1),
            kind: VideoKind::Share,
            version: ViewVersion::Full,
            audio: ViewAudio::On,
        }
    }

    fn webcam() -> VideoView {
        VideoView {
            slot: slot(3),
            kind: VideoKind::Webcam,
            audio: ViewAudio::Off,
            ..full()
        }
    }

    /// Answer to this list, sent by user 2.
    fn answer(views: Vec<VideoView>) -> Result<(), ErrorCode> {
        check(user(2), &VideoViews::new(views).unwrap())
    }

    /// F461: up to the three shares of the channel, and all its webcams.
    #[test]
    fn a_full_mosaic_is_accepted() {
        let share = |index: u64| VideoView {
            slot: slot(index),
            user_id: user(10 + index),
            version: ViewVersion::Light,
            ..full()
        };
        let camera = |index: u64| VideoView {
            slot: slot(index),
            user_id: user(10 + index),
            ..webcam()
        };
        let mosaic: Vec<_> = (0..3).map(share).chain((3..19).map(camera)).collect();
        assert_eq!(answer(mosaic), Ok(()));
        let both = vec![full(), webcam()];
        assert_eq!(answer(both), Ok(()), "share and webcam of one person");
        assert_eq!(answer(Vec::new()), Ok(()));
        let paused = VideoView {
            version: ViewVersion::Paused,
            audio: ViewAudio::Off,
            ..full()
        };
        assert_eq!(answer(vec![paused]), Ok(()));
    }

    #[test]
    fn inconsistent_lists_are_refused() {
        let base = full();
        let second = VideoView {
            slot: slot(1),
            user_id: user(3),
            ..base
        };
        assert_eq!(answer(vec![base, second]), Ok(()));
        for (what, user_id, slot) in [
            ("oneself", user(2), slot(1)),
            ("same video", user(1), slot(1)),
            ("same slot", user(3), slot(0)),
            ("share on a webcam slot", user(3), slot(3)),
        ] {
            let view = VideoView {
                user_id,
                slot,
                ..base
            };
            let list = vec![base, view];
            assert_eq!(answer(list), Err(ErrorCode::InvalidState), "{what}");
        }
        for (what, view) in [
            (
                "webcam on a share slot",
                VideoView {
                    slot: slot(1),
                    ..webcam()
                },
            ),
            (
                "webcam with sound",
                VideoView {
                    audio: ViewAudio::On,
                    ..webcam()
                },
            ),
            (
                "paused with sound",
                VideoView {
                    version: ViewVersion::Paused,
                    ..base
                },
            ),
        ] {
            assert_eq!(answer(vec![view]), Err(ErrorCode::InvalidState), "{what}");
        }
    }

    /// F468: a version is asked for as long as one view wants it; a paused
    /// view (F465) wants none.
    #[test]
    fn versions_follow_the_views() {
        let video = VideoId::share(user(1));
        let light = VideoView {
            version: ViewVersion::Light,
            ..full()
        };
        let paused = VideoView {
            version: ViewVersion::Paused,
            audio: ViewAudio::Off,
            ..full()
        };
        let mut views = Views::default();
        let asked = |views: &Views| {
            [VideoVersion::Full, VideoVersion::Light].map(|version| views.asks_for(video, version))
        };
        assert_eq!(asked(&views), [false, false]);
        views.set(user(2), vec![full()]);
        views.set(user(3), vec![light]);
        assert_eq!(asked(&views), [true, true]);
        assert!(!views.asks_for(VideoId::share(user(9)), VideoVersion::Full));
        views.set(user(2), vec![paused]);
        assert_eq!(asked(&views), [false, true]);
        views.left(user(3));
        assert_eq!(asked(&views), [false, false]);
        views.set(user(2), vec![full()]);
        views.stopped(video);
        assert_eq!(asked(&views), [false, false]);
        assert!(views.lists.is_empty());
    }

    /// F460: a paused view still watches; a webcam is not a share.
    #[test]
    fn the_watchers_of_a_share_include_the_paused_ones() {
        let paused = VideoView {
            version: ViewVersion::Paused,
            audio: ViewAudio::Off,
            ..full()
        };
        let mut views = Views::default();
        views.set(user(4), vec![full(), webcam()]);
        views.set(user(3), vec![webcam()]);
        views.set(user(2), vec![paused]);
        assert_eq!(views.watchers(user(1)), [user(2), user(4)]);
        assert!(views.watchers(user(4)).is_empty());
        views.left(user(2));
        assert_eq!(views.watchers(user(1)), [user(4)]);
        views.stopped(VideoId::share(user(1)));
        assert!(views.watchers(user(1)).is_empty());
        assert!(views.asks_for(VideoId::webcam(user(1)), VideoVersion::Full));
    }
}
