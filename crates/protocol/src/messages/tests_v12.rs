//! Frames added or modified by version 12 (V1.12, several videos at once):
//! round trip of each new message against a hand-written frame, and frames
//! that must be refused.

use serde_json::{Value, json};

use crate::*;

mod limits;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn slot(index: u64) -> VideoSlot {
    VideoSlot::new(index).unwrap()
}

fn read_client(frame: Value) -> Result<ClientFrame, serde_json::Error> {
    serde_json::from_value(frame)
}

fn read_server(frame: Value) -> Result<ServerMessage, serde_json::Error> {
    serde_json::from_value(frame)
}

/// The request gives this hand-written frame, and the frame reads back as
/// the request.
fn assert_client(message: ClientMessage, expected: Value) {
    let frame = ClientFrame {
        request_id: RequestId(1),
        message: message.clone(),
    };
    assert_eq!(serde_json::to_value(&frame).unwrap(), expected);
    assert_eq!(read_client(expected).unwrap().message, message);
}

/// Same for a message of the server.
fn assert_server(message: ServerMessage, expected: Value) {
    assert_eq!(serde_json::to_value(&message).unwrap(), expected);
    assert_eq!(read_server(expected).unwrap(), message);
}

fn limits() -> VideoLimits {
    VideoLimits {
        share_definition: ShareDefinition::new(VideoDefinition::P1080).unwrap(),
        share_frame_rate: FrameRate::Fps30,
        share_bitrate: VideoBitrate::from_kbps(4000).unwrap(),
        webcam_definition: WebcamDefinition::new(VideoDefinition::P720).unwrap(),
        webcam_bitrate: WebcamBitrate::new(1500).unwrap(),
        webcams_per_channel: WebcamsPerChannel::new(4).unwrap(),
    }
}

fn limits_json() -> Value {
    json!({"share_definition": "p1080", "share_frame_rate": 30, "share_bitrate": 4000,
           "webcam_definition": "p720", "webcam_bitrate": 1500, "webcams_per_channel": 4})
}

fn view_json(slot: u64) -> Value {
    json!({"slot": slot, "mark": 7, "user_id": 4, "kind": "share", "version": "full",
           "audio": "on"})
}

#[test]
fn constants_of_version_twelve() {
    assert_eq!((MAX_VIDEO_VIEWS, MAX_SCREEN_TRACKS), (19, 27));
    assert_eq!((LIGHT_SHARE_SIZE, LIGHT_SHARE_MAX_KBPS), ((960, 540), 2500));
    assert_eq!(
        (LIGHT_WEBCAM_SIZE, LIGHT_WEBCAM_MAX_KBPS),
        ((640, 360), 500)
    );
    assert_eq!(LIGHT_FRAME_RATE, 15);
    assert_eq!(
        (VIEW_MARK_EXTENSION_ID, VIEW_MARK_EXTENSION_URI),
        (5, "urn:disvoice:view-mark")
    );
}

#[test]
fn share_and_webcam_requests() {
    use VideoRequest::{SetChannelWebcam, SetVideoLimits, StartWebcam, StopWebcam, UpdateShare};
    let video = ClientMessage::Video;
    assert_client(
        video(UpdateShare {
            source: ShareSource::Window,
            audio: ShareAudio::Silent,
        }),
        json!({"request_id": 1, "type": "update_share", "source": "window", "audio": "silent"}),
    );
    assert_client(
        video(StartWebcam),
        json!({"request_id": 1, "type": "start_webcam"}),
    );
    assert_client(
        video(StopWebcam { user_id: user(4) }),
        json!({"request_id": 1, "type": "stop_webcam", "user_id": 4}),
    );
    assert_client(
        video(SetChannelWebcam {
            channel_id: channel(2),
            policy: SharePolicy::Nobody,
        }),
        json!({"request_id": 1, "type": "set_channel_webcam", "channel_id": 2,
               "policy": "nobody"}),
    );
    assert_client(
        video(SetVideoLimits { limits: limits() }),
        json!({"request_id": 1, "type": "set_video_limits", "limits": limits_json()}),
    );
}

/// F469: a voice channel carries its right to send a webcam, apart from the
/// one to share; a text channel has neither.
#[test]
fn a_voice_channel_carries_its_webcam_right() {
    let kind = ChannelKind::Voice {
        playback: crate::PlaybackPolicy::default(),
        bitrate: Bitrate::DEFAULT,
        share: SharePolicy::Everyone,
        webcam: SharePolicy::Admins,
    };
    let json = json!({"type": "voice", "bitrate": 64, "share": "everyone", "webcam": "admins",
                      "playback": "everyone"});
    assert_eq!(serde_json::to_value(kind).unwrap(), json);
    assert_eq!(serde_json::from_value::<ChannelKind>(json).unwrap(), kind);
    let absent = json!({"type": "voice", "bitrate": 64, "share": "everyone"});
    assert!(serde_json::from_value::<ChannelKind>(absent).is_err());
}

#[test]
fn views_request() {
    let views = vec![
        VideoView {
            slot: VideoSlot::FIRST,
            mark: ViewMark(7),
            user_id: user(4),
            kind: VideoKind::Share,
            version: ViewVersion::Full,
            audio: ViewAudio::On,
        },
        VideoView {
            slot: slot(3),
            mark: ViewMark(0),
            user_id: user(5),
            kind: VideoKind::Webcam,
            version: ViewVersion::Paused,
            audio: ViewAudio::Off,
        },
    ];
    assert_client(
        ClientMessage::Video(VideoRequest::SetVideoViews {
            views: VideoViews::new(views).unwrap(),
        }),
        json!({"request_id": 1, "type": "set_video_views", "views": [
            view_json(0),
            {"slot": 3, "mark": 0, "user_id": 5, "kind": "webcam", "version": "paused",
             "audio": "off"},
        ]}),
    );
    assert_client(
        ClientMessage::Video(VideoRequest::SetVideoViews {
            views: VideoViews::new(Vec::new()).unwrap(),
        }),
        json!({"request_id": 1, "type": "set_video_views", "views": []}),
    );
}

#[test]
fn a_screen_offer_says_what_its_lines_carry() {
    use TrackRole::{ShareAudio, ShareFull, ShareLight, View, ViewAudio, WebcamFull, WebcamLight};
    let roles = [
        ShareFull,
        ShareLight,
        ShareAudio,
        WebcamFull,
        WebcamLight,
        View { slot: slot(18) },
        ViewAudio { slot: slot(2) },
    ];
    let tracks = roles.into_iter().enumerate().map(|(mid, role)| {
        let mid = MediaId::new(mid.to_string()).unwrap();
        OfferedTrack { mid, role }
    });
    let sdp = SessionDescription::new("v=0\r\n").unwrap();
    let tracks = OfferedTracks::new(tracks.collect()).unwrap();
    assert_client(
        ClientMessage::SdpOffer {
            session: OfferSession::Screen { tracks },
            sdp,
        },
        json!({"request_id": 1, "type": "sdp_offer", "session": "screen", "tracks": [
            {"mid": "0", "role": "share_full"},
            {"mid": "1", "role": "share_light"},
            {"mid": "2", "role": "share_audio"},
            {"mid": "3", "role": "webcam_full"},
            {"mid": "4", "role": "webcam_light"},
            {"mid": "5", "role": "view", "slot": 18},
            {"mid": "6", "role": "view_audio", "slot": 2},
        ], "sdp": "v=0\r\n"}),
    );
}

#[test]
fn share_and_webcam_events() {
    let (user_id, channel_id) = (user(4), channel(2));
    assert_server(
        ServerMessage::Video(VideoEvent::ShareUpdated {
            share: ShareInfo {
                user_id,
                channel_id,
                source: ShareSource::Window,
                audio: ShareAudio::WithAudio,
            },
        }),
        json!({"type": "share_updated", "share": {"user_id": 4, "channel_id": 2,
               "source": "window", "audio": "with_audio"}}),
    );
    assert_server(
        ServerMessage::Video(VideoEvent::WebcamStarted {
            user_id,
            channel_id,
        }),
        json!({"type": "webcam_started", "user_id": 4, "channel_id": 2}),
    );
    assert_server(
        ServerMessage::Video(VideoEvent::WebcamStopped {
            user_id,
            channel_id,
            reason: ShareStopReason::Stopped,
        }),
        json!({"type": "webcam_stopped", "user_id": 4, "channel_id": 2, "reason": "stopped"}),
    );
}

#[test]
fn versions_views_and_watchers_events() {
    use VideoVersion::{Full, Light};
    for (kind, word) in [(VideoKind::Share, "share"), (VideoKind::Webcam, "webcam")] {
        assert_server(
            ServerMessage::Video(VideoEvent::VideoVersionsWanted {
                kind,
                versions: WantedVersions::new(vec![Full, Light]).unwrap(),
            }),
            json!({"type": "video_versions_wanted", "kind": word, "versions": ["full", "light"]}),
        );
    }
    let served = ServedView {
        slot: slot(3),
        mark: ViewMark(9),
        version: ViewVersion::Light,
    };
    assert_server(
        ServerMessage::Video(VideoEvent::VideoViewsServed {
            views: ServedViews::new(vec![served]).unwrap(),
        }),
        json!({"type": "video_views_served",
               "views": [{"slot": 3, "mark": 9, "version": "light"}]}),
    );
    assert_server(
        ServerMessage::Video(VideoEvent::ShareWatchers {
            user_id: user(4),
            watchers: vec![user(1), user(2)],
        }),
        json!({"type": "share_watchers", "user_id": 4, "watchers": [1, 2]}),
    );
    assert_server(
        ServerMessage::Video(VideoEvent::VideoLimitsChanged { limits: limits() }),
        json!({"type": "video_limits_changed", "limits": limits_json()}),
    );
}

#[test]
fn the_webcam_limit_has_its_error() {
    assert_server(
        ServerMessage::Error {
            request_id: Some(RequestId(4)),
            error: ErrorCode::WebcamLimitReached,
        },
        json!({"type": "error", "request_id": 4, "error": {"code": "webcam_limit_reached"}}),
    );
}

#[test]
fn offers_without_valid_roles_are_refused() {
    let offer = |session: &str, tracks: Value| {
        read_client(
            json!({"request_id": 1, "type": "sdp_offer", "session": session,
                           "tracks": tracks, "sdp": "v=0\r\n"}),
        )
    };
    let many = |count: usize| {
        (0..count)
            .map(|mid| json!({"mid": mid.to_string(), "role": "share_full"}))
            .collect::<Vec<_>>()
    };
    assert!(offer("screen", json!([])).is_ok());
    assert!(offer("screen", json!(many(27))).is_ok());
    for refused in [
        json!(many(28)),
        json!([{"mid": "0", "role": "screen"}]),
        json!([{"mid": "0"}]),
        json!([{"role": "share_full"}]),
        json!([{"mid": "0", "role": "view"}]),
        json!([{"mid": "0", "role": "view", "slot": 19}]),
        Value::Null,
    ] {
        assert!(offer("screen", refused.clone()).is_err(), "{refused}");
    }
    assert!(offer("webcam", json!([])).is_err());
    let absent = json!({"request_id": 1, "type": "sdp_offer", "session": "screen",
                        "sdp": "v=0\r\n"});
    assert!(read_client(absent).is_err());
}

#[test]
fn views_out_of_bounds_are_refused() {
    let request = |views: Vec<Value>| {
        read_client(json!({"request_id": 1, "type": "set_video_views", "views": views}))
    };
    assert!(request((0..19).map(view_json).collect()).is_ok());
    assert!(request(vec![view_json(0); 20]).is_err());
    for (field, value) in [
        ("slot", json!(19)),
        ("slot", json!(-1)),
        ("mark", json!(256)),
        ("user_id", json!(0)),
        ("kind", json!("screen")),
        ("version", json!("small")),
        ("audio", json!(true)),
    ] {
        let mut view = view_json(0);
        view[field] = value.clone();
        assert!(request(vec![view]).is_err(), "{field}: {value}");
        let mut view = view_json(0);
        view.as_object_mut().unwrap().remove(field);
        assert!(request(vec![view]).is_err(), "{field} absent");
    }
}

#[test]
fn messages_of_version_eleven_are_gone() {
    for frame in [
        json!({"request_id": 1, "type": "watch_share", "user_id": 4}),
        json!({"request_id": 1, "type": "unwatch_share"}),
    ] {
        assert!(read_client(frame.clone()).is_err(), "{frame}");
    }
    assert!(read_server(json!({"type": "share_bitrate_changed", "max_bitrate": 6000})).is_err());
}

/// The fullest frames of version 12 fit in a WebSocket frame.
#[test]
fn largest_v12_frames_fit() {
    let views: Vec<Value> = (0..19).map(view_json).collect();
    let views = json!({"request_id": u32::MAX, "type": "set_video_views", "views": views});
    let tracks: Vec<Value> = (0..27)
        .map(|_| json!({"mid": "m".repeat(16), "role": "view_audio", "slot": 2}))
        .collect();
    let line = "a=ssrc:3957432721 msid:user-12 zac3aKN7XnyCYIfcMkVf\r\n";
    let offer = json!({"request_id": u32::MAX, "type": "sdp_offer", "session": "screen",
                       "tracks": tracks, "sdp": line.repeat(MAX_SDP_CHARS / line.len())});
    for frame in [views, offer] {
        let frame = read_client(frame).unwrap();
        let json = serde_json::to_string(&frame).unwrap();
        assert!(json.len() <= MAX_FRAME_BYTES, "{} bytes", json.len());
    }
}
