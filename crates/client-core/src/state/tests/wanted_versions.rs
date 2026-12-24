//! Versions of my videos the server wants (F468).

use disvoice_protocol::{
    ShareAudio, ShareInfo, ShareSource, ShareStopReason, VideoEvent, VideoKind, VideoVersion,
    WantedVersions,
};

use super::*;

fn wanted(kind: VideoKind, versions: &[VideoVersion]) -> ServerMessage {
    let versions = WantedVersions::new(versions.to_vec()).unwrap();
    ServerMessage::Video(VideoEvent::VideoVersionsWanted { kind, versions })
}

fn started(sharer: u64) -> ServerMessage {
    let share = ShareInfo {
        user_id: id(sharer),
        channel_id: id(1),
        source: ShareSource::Screen,
        audio: ShareAudio::Silent,
    };
    ServerMessage::ShareStarted { share }
}

fn stopped(sharer: u64) -> ServerMessage {
    ServerMessage::ShareStopped {
        user_id: id(sharer),
        channel_id: id(1),
        reason: ShareStopReason::Stopped,
    }
}

/// Nothing to send before the first list; then the last one counts, share
/// and webcam apart, through a refreshed view included: the server does not
/// repeat it.
#[test]
fn the_last_list_is_kept_for_each_video() {
    let mut state = ServerState::from_welcome(&welcome());
    let of = |state: &ServerState, kind| state.wanted_versions(kind).as_slice().to_vec();
    state.apply(&started(1));
    assert!(of(&state, VideoKind::Share).is_empty());
    let both = [VideoVersion::Light, VideoVersion::Full];
    state.apply(&wanted(VideoKind::Share, &both[..1]));
    state.apply(&wanted(VideoKind::Share, &both));
    state.apply(&wanted(VideoKind::Webcam, &both[..1]));
    let server = welcome().server;
    state.apply(&ServerMessage::ViewRefreshed { server });
    assert_eq!(of(&state, VideoKind::Share), both);
    assert_eq!(of(&state, VideoKind::Webcam), both[..1]);
}

/// My share starts and ends wanted by nobody; another's changes nothing.
#[test]
fn a_new_share_is_wanted_by_nobody() {
    let full = [VideoVersion::Full];
    for forgotten in [started(1), stopped(1)] {
        let mut state = ServerState::from_welcome(&welcome());
        state.apply(&wanted(VideoKind::Share, &full));
        for kept in [started(2), stopped(2)] {
            state.apply(&kept);
            assert_eq!(state.wanted_versions(VideoKind::Share).as_slice(), full);
        }
        state.apply(&forgotten);
        assert!(
            state
                .wanted_versions(VideoKind::Share)
                .as_slice()
                .is_empty()
        );
    }
}
