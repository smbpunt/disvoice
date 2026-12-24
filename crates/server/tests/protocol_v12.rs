//! Protocol 12 (T166), against a real server: a version 11 client is
//! refused; values out of range and offers whose roles do not go with their
//! lines too; so are the lists of views that contradict themselves, and the
//! requests of the tasks to come answer `invalid_state`. A share watched from
//! end to end: `screen_relay.rs`; several at once: `screen_views.rs`.

mod common;
mod raw_common;
mod screen_common;
mod support;
mod voice_common;

use common::{Client, config, start_server};
use disvoice_protocol::{
    ClientMessage, ErrorCode, MediaId, OfferSession, OfferedTrack, PROTOCOL_VERSION, RequestId,
    ServerMessage, TrackRole, UserId, VideoKind, VideoLimits, VideoRequest, VideoSlot, VideoView,
    ViewAudio, ViewVersion,
};
use raw_common::{Raw, Received};
use screen_common::frames::frames_from;
use screen_common::{KBPS, MEDIA_WAIT, Part, ScreenClient, screen_offer, seated, share, watch};
use tokio_tungstenite::tungstenite::Message;
use voice_common::{Member, full_view, join, set_views, start, start_with_admin};

/// A client speaking version 11 (0.10.0) receives `unsupported_version` with
/// version 12, then the connection closes.
#[tokio::test]
async fn version_eleven_clients_are_refused() {
    assert_eq!(PROTOCOL_VERSION, 12);
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", 11).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version: 12 });
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// Out of the bounds of their types, the requests of version 12 are
/// `malformed_message`; so are those it removed.
#[tokio::test]
async fn frames_out_of_bounds_are_malformed() {
    let server = start().await;
    let mut raw = Raw::open(server.server.local_addr()).await;
    raw.log_in(&Client::new().identity, "alice").await;
    let view = |slot: u8, mark: u16| {
        format!(
            r#"{{"slot":{slot},"mark":{mark},"user_id":1,"kind":"share","version":"full","audio":"on"}}"#
        )
    };
    let views = |list: &str| format!(r#""type":"set_video_views","views":[{list}]"#);
    let limits = |rate: u8, webcams: u8| {
        format!(
            r#""type":"set_video_limits","limits":{{"share_definition":"p1080","share_frame_rate":{rate},"share_bitrate":8000,"webcam_definition":"p720","webcam_bitrate":3000,"webcams_per_channel":{webcams}}}"#
        )
    };
    for body in [
        views(&view(19, 0)),
        views(&view(0, 256)),
        views(&vec![view(0, 0); 20].join(",")),
        limits(45, 8),
        limits(30, 17),
        r#""type":"watch_share","user_id":1"#.to_owned(),
        r#""type":"unwatch_share""#.to_owned(),
        r#""type":"sdp_offer","session":"screen","sdp":"v=0""#.to_owned(),
    ] {
        let frame = format!(r#"{{"request_id":900,{body}}}"#);
        raw.send_raw(Message::text(frame)).await;
        let ServerMessage::Error { error, .. } = raw.error().await else {
            unreachable!()
        };
        assert_eq!(error, ErrorCode::MalformedMessage, "{body}");
    }
}

/// Until their tasks, the other requests answer `invalid_state`, to an admin
/// in voice too, and announce nothing.
#[tokio::test]
async fn requests_of_the_tasks_to_come_are_refused() {
    let client = Client::new();
    let server = start_with_admin(&client).await;
    let mut admin = Member::connect_as(&server, client, "chef").await;
    admin.request(join(server.lobby)).await.unwrap();
    let user_id = admin.user_id;
    for request in [
        VideoRequest::StartWebcam,
        VideoRequest::StopWebcam { user_id },
        VideoRequest::SetVideoLimits {
            limits: VideoLimits::default(),
        },
    ] {
        let answer = admin.request(ClientMessage::Video(request.clone())).await;
        assert_eq!(answer, Err(ErrorCode::InvalidState), "{request:?}");
    }
    let newcomer = Member::connect(&server, "arrivant").await;
    let welcomed = &newcomer.connection.welcome().server;
    assert_eq!(welcomed.video_limits, VideoLimits::default());
    assert_eq!(welcomed.webcams, []);
}

/// Lists around the valid `view` that contradict themselves or the slots.
fn contradictory_lists(view: VideoView, other: UserId) -> Vec<Vec<VideoView>> {
    let slot = |index| VideoSlot::new(index).unwrap();
    let on_slot = |index| VideoView {
        slot: slot(index),
        ..view
    };
    let webcam = VideoView {
        kind: VideoKind::Webcam,
        audio: ViewAudio::Off,
        ..on_slot(3)
    };
    let elsewhere = VideoView {
        user_id: other,
        ..view
    };
    let paused_with_sound = VideoView {
        version: ViewVersion::Paused,
        ..view
    };
    let webcam_with_sound = VideoView {
        audio: ViewAudio::On,
        ..webcam
    };
    let webcam_on_a_share_slot = VideoView {
        slot: slot(2),
        ..webcam
    };
    vec![
        // The same video twice, then the same slot twice.
        vec![view, on_slot(1)],
        vec![view, elsewhere],
        vec![paused_with_sound],
        vec![webcam_with_sound],
        vec![on_slot(3)],
        vec![webcam_on_a_share_slot],
    ]
}

/// F461: a list that contradicts itself is refused whole and changes nothing,
/// and nobody watches from outside voice.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_list_of_views_changes_nothing() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let mut outside = Member::connect(&server, "dehors").await;
    let sharer = share(&mut alice, KBPS, true).await;
    let viewer = watch(&mut bob, alice.user_id).await;
    let view = full_view(alice.user_id);
    let mut lists = contradictory_lists(view, outside.user_id);
    lists.push(vec![full_view(bob.user_id)]);
    for views in lists {
        let answer = bob.request(set_views(&views)).await;
        assert_eq!(answer, Err(ErrorCode::InvalidState), "{views:?}");
    }
    let outside_voice = outside.request(set_views(&[view])).await;
    assert_eq!(outside_voice, Err(ErrorCode::InvalidState));
    assert_eq!(outside.request(set_views(&[])).await, Ok(()));

    let before = frames_from(&viewer.snapshot(), alice.user_id);
    let alice_id = alice.user_id;
    assert!(
        viewer
            .wait_until(MEDIA_WAIT, |stats| {
                frames_from(stats, alice_id) >= before + 30 && stats.audio.len() >= 10
            })
            .await,
        "the share is still watched"
    );
    viewer.stop().await;
    sharer.stop().await;
}

/// The roles of an offer go with the kind and the direction of its lines,
/// or the offer is refused; with its true roles, the same one is accepted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_offer_whose_roles_do_not_fit_is_refused() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, KBPS, true).await;
    bob.request(set_views(&[full_view(alice.user_id)]))
        .await
        .unwrap();
    let (viewer, offer) = ScreenClient::start(&bob, Part::Viewer).await;
    let slot = VideoSlot::FIRST;
    let track = |mid: &str, role| OfferedTrack {
        mid: MediaId::new(mid).unwrap(),
        role,
    };
    let ClientMessage::SdpOffer {
        session: OfferSession::Screen { tracks },
        sdp,
    } = &offer
    else {
        unreachable!()
    };
    let [video, audio] = tracks.as_slice() else {
        panic!("a viewer offers a picture and a sound: {tracks:?}");
    };
    let (video, audio) = (video.mid.as_str(), audio.mid.as_str());
    for tracks in [
        vec![],
        vec![track(video, TrackRole::View { slot })],
        vec![
            track(video, TrackRole::ShareFull),
            track(audio, TrackRole::ShareAudio),
        ],
        vec![
            track(video, TrackRole::ViewAudio { slot }),
            track(audio, TrackRole::View { slot }),
        ],
        vec![
            track(video, TrackRole::View { slot }),
            track("zz", TrackRole::ViewAudio { slot }),
        ],
    ] {
        let refused = screen_offer(sdp.as_str().to_owned(), tracks.clone());
        let answer = bob.request(refused).await;
        assert_eq!(answer, Err(ErrorCode::InvalidState), "{tracks:?}");
    }
    assert_eq!(bob.request(offer).await, Ok(()));
    viewer.stop().await;
    sharer.stop().await;
}

/// A refused offer changes nothing, even from another session of the client
/// (new DTLS fingerprint), which would replace the open one if accepted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_offer_keeps_the_open_session() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, KBPS, false).await;
    let viewer = watch(&mut bob, alice.user_id).await;
    let (other, offer) = ScreenClient::start(&bob, Part::Viewer).await;
    let ClientMessage::SdpOffer { sdp, .. } = offer else {
        unreachable!()
    };
    let refused = screen_offer(sdp.into_inner(), Vec::new());
    assert_eq!(bob.request(refused).await, Err(ErrorCode::InvalidState));
    let before = viewer.snapshot().frames.len();
    assert!(
        viewer
            .wait_until(MEDIA_WAIT, |stats| stats.frames.len() >= before + 30)
            .await,
        "the open session still receives"
    );
    assert!(!viewer.snapshot().closed);
    other.stop().await;
    viewer.stop().await;
    sharer.stop().await;
}
