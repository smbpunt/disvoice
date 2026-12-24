//! Rules of `set_video_views` (F461, F468): which list of views is
//! accepted, and what it makes its viewer watch. Pure logic.
//!
//! For now the server serves a single view: the full version of a share,
//! with its sound, on the first slot.

use disvoice_protocol::{
    ErrorCode, UserId, VideoKind, VideoSlot, VideoView, VideoViews, ViewAudio, ViewVersion,
};

/// Sharer watched by `viewer` with this list; `None`: it is empty. What the
/// server cannot serve is refused with `invalid_state`, and changes nothing.
pub(crate) fn watched_sharer(
    viewer: UserId,
    views: &VideoViews,
) -> Result<Option<UserId>, ErrorCode> {
    match views.as_slice() {
        [] => Ok(None),
        [view] if is_served(viewer, view) => Ok(Some(view.user_id)),
        [_] | [_, _, ..] => Err(ErrorCode::InvalidState),
    }
}

fn is_served(viewer: UserId, view: &VideoView) -> bool {
    view.user_id != viewer
        && view.slot == VideoSlot::FIRST
        && view.kind == VideoKind::Share
        && view.version == ViewVersion::Full
        && view.audio == ViewAudio::On
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::ViewMark;

    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn slot(index: u64) -> VideoSlot {
        VideoSlot::new(index).unwrap()
    }

    /// Full view of the share of user 1.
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

    /// What user 2 watches with this list.
    fn watched(views: Vec<VideoView>) -> Result<Option<UserId>, ErrorCode> {
        watched_sharer(user(2), &VideoViews::new(views).unwrap())
    }

    #[test]
    fn a_single_full_view_of_a_share_is_served() {
        assert_eq!(watched(vec![full()]), Ok(Some(user(1))));
        assert_eq!(watched(Vec::new()), Ok(None));
    }

    #[test]
    fn other_lists_are_refused() {
        let base = full();
        let webcam = VideoView {
            slot: slot(3),
            kind: VideoKind::Webcam,
            audio: ViewAudio::Off,
            ..base
        };
        for (what, view) in [
            (
                "oneself",
                VideoView {
                    user_id: user(2),
                    ..base
                },
            ),
            (
                "second slot",
                VideoView {
                    slot: slot(1),
                    ..base
                },
            ),
            (
                "share on a webcam slot",
                VideoView {
                    slot: slot(3),
                    ..base
                },
            ),
            (
                "webcam on a share slot",
                VideoView {
                    kind: VideoKind::Webcam,
                    ..base
                },
            ),
            ("webcam", webcam),
            (
                "light",
                VideoView {
                    version: ViewVersion::Light,
                    ..base
                },
            ),
            (
                "paused with sound",
                VideoView {
                    version: ViewVersion::Paused,
                    ..base
                },
            ),
            (
                "without sound",
                VideoView {
                    audio: ViewAudio::Off,
                    ..base
                },
            ),
        ] {
            assert_eq!(watched(vec![view]), Err(ErrorCode::InvalidState), "{what}");
        }
        let second = VideoView {
            slot: slot(1),
            user_id: user(3),
            ..base
        };
        assert_eq!(watched(vec![base, second]), Err(ErrorCode::InvalidState));
    }
}
