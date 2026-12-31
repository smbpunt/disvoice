//! Webcams and viewers of the shares, as the server tells them (F460, F478).

use disvoice_protocol::{
    ChannelInfo, ShareAudio, ShareInfo, SharePolicy, ShareSource, ShareStopReason, VideoEvent,
    WebcamInfo,
};

use super::*;

fn voice_channel(value: u64, webcam: SharePolicy) -> ChannelInfo {
    let mut channel = channel(value);
    channel.kind = ChannelKind::Voice {
        playback: disvoice_protocol::PlaybackPolicy::default(),
        bitrate: disvoice_protocol::Bitrate::from_kbps(64).unwrap(),
        share: SharePolicy::Everyone,
        webcam,
    };
    channel
}

fn webcam(user: u64, channel: u64) -> WebcamInfo {
    WebcamInfo {
        user_id: id(user),
        channel_id: id(channel),
    }
}

fn on(user: u64, channel: u64) -> ServerMessage {
    ServerMessage::Video(VideoEvent::WebcamStarted {
        user_id: id(user),
        channel_id: id(channel),
    })
}

fn off(user: u64, channel: u64) -> ServerMessage {
    ServerMessage::Video(VideoEvent::WebcamStopped {
        user_id: id(user),
        channel_id: id(channel),
        reason: ShareStopReason::Stopped,
    })
}

fn shared(user: u64, channel: u64) -> ServerMessage {
    ServerMessage::ShareStarted {
        share: ShareInfo {
            user_id: id(user),
            channel_id: id(channel),
            source: ShareSource::Screen,
            audio: ShareAudio::Silent,
        },
    }
}

fn watched(sharer: u64, watchers: &[u64]) -> ServerMessage {
    let watchers = watchers.iter().map(|user| id(*user)).collect();
    ServerMessage::Video(VideoEvent::ShareWatchers {
        user_id: id(sharer),
        watchers,
    })
}

/// Voice channels 10 and 11, both open to every webcam.
fn state() -> ServerState {
    let mut welcome = welcome();
    welcome.server.channels = layout();
    welcome.server.webcams = vec![webcam(2, 10)];
    ServerState::from_welcome(&welcome)
}

fn layout() -> Vec<ChannelInfo> {
    vec![
        voice_channel(10, SharePolicy::Everyone),
        voice_channel(11, SharePolicy::Everyone),
    ]
}

/// Those of the snapshot, then each one turned on or off, a disconnection
/// included.
#[test]
fn the_webcams_follow_the_server() {
    let mut state = state();
    assert_eq!(state.webcams(), [webcam(2, 10)]);
    state.apply(&on(3, 11));
    state.apply(&on(1, 10));
    state.apply(&on(3, 11));
    assert_eq!(
        state.webcams(),
        [webcam(2, 10), webcam(1, 10), webcam(3, 11)]
    );
    state.apply(&off(2, 10));
    state.apply(&ServerMessage::UserDisconnected { user_id: id(3) });
    assert_eq!(state.webcams(), [webcam(1, 10)]);
    let mut server = welcome().server;
    server.webcams = vec![webcam(4, 10)];
    state.apply(&ServerMessage::ViewRefreshed { server });
    assert_eq!(state.webcams(), [webcam(4, 10)]);
}

/// The last list counts, an empty one too; it goes with its share, and starts
/// from nothing with the next one or with a refreshed view.
#[test]
fn the_viewers_of_a_share_go_with_it() {
    let mut state = state();
    let watchers = |state: &ServerState| state.share_watchers(id(2)).to_vec();
    state.apply(&shared(2, 10));
    assert!(watchers(&state).is_empty());
    state.apply(&watched(2, &[3, 5]));
    assert_eq!(watchers(&state), [id(3), id(5)]);
    assert!(state.share_watchers(id(3)).is_empty());
    state.apply(&watched(2, &[]));
    assert!(watchers(&state).is_empty());

    let stopped = ServerMessage::ShareStopped {
        user_id: id(2),
        channel_id: id(10),
        reason: ShareStopReason::Stopped,
    };
    let refreshed = ServerMessage::ViewRefreshed {
        server: welcome().server,
    };
    let left = ServerMessage::UserDisconnected { user_id: id(2) };
    for forgotten in [stopped, refreshed, left, shared(2, 10)] {
        state.apply(&shared(2, 10));
        state.apply(&watched(2, &[3]));
        state.apply(&forgotten);
        assert!(watchers(&state).is_empty(), "{forgotten:?}");
    }
}

/// A channel I no longer see takes its videos with it, without a word of the
/// server about them.
#[test]
fn the_videos_of_a_gone_channel_are_forgotten() {
    let mut state = state();
    state.apply(&on(3, 11));
    for (sharer, channel) in [(2, 10), (3, 11)] {
        state.apply(&shared(sharer, channel));
        state.apply(&watched(sharer, &[5]));
    }
    state.apply(&ServerMessage::LayoutChanged {
        categories: Vec::new(),
        channels: layout()[1..].to_vec(),
    });
    assert_eq!(state.webcams(), [webcam(3, 11)]);
    assert!(state.share_watchers(id(2)).is_empty());
    assert_eq!(state.share_watchers(id(3)), [id(5)]);
}

/// F469: the right of the channel, for a member and for an admin.
#[test]
fn the_right_of_the_channel_says_who_may_film() {
    let films = |state: &ServerState, channel| {
        state.may_in(
            id(channel),
            crate::state::rights::ChannelAction::TurnWebcamOn,
        )
    };
    for (policy, member, admin) in [
        (SharePolicy::Everyone, true, true),
        (SharePolicy::Admins, false, true),
        (SharePolicy::Nobody, false, false),
    ] {
        let mut welcome = welcome();
        welcome.server.channels = vec![voice_channel(10, policy), channel(12)];
        let mut state = ServerState::from_welcome(&welcome);
        assert_eq!(films(&state, 10), member, "{policy:?}");
        assert!(!films(&state, 12) && !films(&state, 99));
        state.apply(&ServerMessage::RoleChanged {
            user_id: id(1),
            role: Role::Admin,
        });
        assert_eq!(films(&state, 10), admin, "{policy:?}");
    }
}
