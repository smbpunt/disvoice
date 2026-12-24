//! Screen share relay end to end, on a real server on
//! loopback (F117, F120, F124, F125): nothing is received without
//! a view, key frame requested at the arrival of a viewer (and of a
//! sharer who starts watching), switch from one share to another without
//! renegotiation, video refused in the voice session, `screen` session
//! closed at the departure from voice, ICE candidates validated and limited to 16. The
//! bitrate cap: `screen_cap.rs`.

mod common;
mod screen_common;
mod voice_common;

use std::time::{Duration, Instant};

use disvoice_protocol::{
    ClientMessage, ErrorCode, IceCandidateLine, MediaId, MediaSession, OfferSession, OfferedTrack,
    ServerMessage, SessionDescription, ShareAudio, ShareSource, TrackRole,
};
use screen_common::{
    KBPS, MEDIA_WAIT, Part, ScreenClient, Stats, frames_from, screen_offer, seated, share, watch,
};
use str0m::Rtc;
use str0m::media::{Direction, MediaKind};
use voice_common::{Member, full_view, set_views, start};

/// F120: the server sends a share only to those who watch it; whoever
/// watches nothing cannot even open a `screen` session, and no longer
/// watching cuts the flow.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_is_received_without_a_view() {
    let server = start().await;
    let lobby = server.lobby;
    let mut alice = seated(&server, "alice", lobby).await;
    let mut carol = seated(&server, "carole", lobby).await;
    let mut bob = seated(&server, "bob", lobby).await;
    let mut dave = seated(&server, "dave", lobby).await;
    let alice_share = share(&mut alice, KBPS, true).await;
    let carol_share = share(&mut carol, KBPS, true).await;

    let (_, offer) = ScreenClient::start(&dave, Part::Viewer).await;
    assert_eq!(dave.request(offer).await, Err(ErrorCode::InvalidState));

    let viewer = watch(&mut bob, carol.user_id).await;
    let enough = |stats: &Stats| stats.frames.len() >= 30 && stats.audio.len() >= 10;
    assert!(viewer.wait_until(MEDIA_WAIT, enough).await);
    let stats = viewer.snapshot();
    assert!(stats.frames[0].keyframe, "the flow starts with a key frame");
    assert_eq!(frames_from(&stats, alice.user_id), 0, "{stats:?}");
    assert!(
        stats
            .audio
            .iter()
            .all(|sharer| *sharer == carol.user_id.get())
    );

    bob.request(set_views(&[])).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let after_unwatch = viewer.snapshot().frames.len();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(
        viewer.snapshot().frames.len(),
        after_unwatch,
        "nothing more once nothing is watched"
    );
    viewer.stop().await;
    alice_share.stop().await;
    carol_share.stop().await;
}

/// F120: when the session of a viewer is established, the server requests
/// a key frame from the sharer, and the viewer starts with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_keyframe_is_requested_when_a_spectator_arrives() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, KBPS, false).await;
    // Without a viewer, no request: only the initial key frame.
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(sharer.snapshot().keyframe_requests, 0);

    let viewer = watch(&mut bob, alice.user_id).await;
    assert!(
        sharer
            .wait_until(MEDIA_WAIT, |stats| stats.keyframe_requests >= 1)
            .await,
        "no key frame request at the arrival of the viewer"
    );
    assert!(
        viewer
            .wait_until(MEDIA_WAIT, |s| s.frames.len() >= 10)
            .await
    );
    let frames = viewer.snapshot().frames;
    assert!(frames[0].keyframe, "{:?}", frames[0]);
    // Contiguous numbers starting from the key frame: nothing lost.
    for pair in frames.windows(2) {
        assert_eq!(pair[1].sequence, pair[0].sequence + 1);
    }
    viewer.stop().await;
    sharer.stop().await;
}

/// F120: a sharer whose session is already established starts watching
/// another share; their renegotiation adds the receiving tracks, and
/// the server requests a key frame for them right away.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sharer_who_starts_watching_gets_a_keyframe() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut carol = seated(&server, "carole", server.lobby).await;
    let alice_share = share(&mut alice, KBPS, false).await;
    let carol_share = share(&mut carol, KBPS, false).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let before = carol_share.snapshot().keyframe_requests;

    let watch = set_views(&[full_view(carol.user_id)]);
    alice.request(watch).await.unwrap();
    let receive = [
        (MediaKind::Video, Direction::RecvOnly),
        (MediaKind::Audio, Direction::RecvOnly),
    ];
    alice_share.renegotiate(&mut alice, &receive).await;
    assert!(
        carol_share
            .wait_until(MEDIA_WAIT, |stats| stats.keyframe_requests > before)
            .await,
        "no key frame request after the renegotiation"
    );
    let carol_id = carol.user_id;
    assert!(
        alice_share
            .wait_until(MEDIA_WAIT, |stats| frames_from(stats, carol_id) >= 5)
            .await
    );
    let frames = alice_share.snapshot().frames;
    assert!(frames[0].keyframe, "{:?}", frames[0]);
    alice_share.stop().await;
    carol_share.stop().await;
}

/// Nothing from the `screen` session (offer or answer) arrives within 500 ms.
async fn assert_no_screen_signaling(member: &mut Member) {
    let renegotiation = tokio::time::timeout(
        Duration::from_millis(500),
        member.expect(|message| {
            matches!(
                message,
                ServerMessage::SdpOffer {
                    session: MediaSession::Screen,
                    ..
                } | ServerMessage::SdpAnswer {
                    session: MediaSession::Screen,
                    ..
                }
            )
        }),
    )
    .await;
    assert!(renegotiation.is_err(), "{renegotiation:?}");
}

/// F120: switching from one share to another renegotiates nothing: the server
/// changes the source of the receiving tracks and restarts from a key frame.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn switching_shares_needs_no_renegotiation() {
    let server = start().await;
    let lobby = server.lobby;
    let mut alice = seated(&server, "alice", lobby).await;
    let mut carol = seated(&server, "carole", lobby).await;
    let mut bob = seated(&server, "bob", lobby).await;
    let alice_share = share(&mut alice, KBPS, true).await;
    let carol_share = share(&mut carol, KBPS, true).await;
    let viewer = watch(&mut bob, alice.user_id).await;
    assert!(
        viewer
            .wait_until(MEDIA_WAIT, |s| s.frames.len() >= 10)
            .await
    );

    let switch = set_views(&[full_view(carol.user_id)]);
    let switched_at = Instant::now();
    bob.request(switch).await.unwrap();
    let carol_id = carol.user_id;
    assert!(
        viewer
            .wait_until(MEDIA_WAIT, |stats| frames_from(stats, carol_id) >= 10)
            .await
    );
    let stats = viewer.snapshot();
    let first = stats
        .frames
        .iter()
        .find(|frame| frame.sharer == carol_id.get())
        .unwrap();
    assert!(first.keyframe, "switch through a key frame");
    let late_alice = stats
        .frames
        .iter()
        .filter(|frame| frame.sharer == alice.user_id.get() && frame.at > first.at)
        .count();
    assert_eq!(late_alice, 0, "nothing more from the old share");
    assert!(first.at - switched_at < Duration::from_secs(2));
    // No signaling of the `screen` session after the switch.
    assert_no_screen_signaling(&mut bob).await;
    viewer.stop().await;
    alice_share.stop().await;
    carol_share.stop().await;
}

/// The voice session accepts only audio; the `screen` session refuses
/// what goes beyond its content (two sending videos).
#[tokio::test]
async fn a_video_offer_in_the_voice_session_is_refused() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut rtc = Rtc::builder().build(Instant::now());
    let mut changes = rtc.sdp_api();
    changes.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
    changes.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let offer = changes.apply().unwrap().0.to_sdp_string();
    let voice = ClientMessage::SdpOffer {
        session: OfferSession::Voice,
        sdp: SessionDescription::new(offer).unwrap(),
    };
    assert_eq!(alice.request(voice).await, Err(ErrorCode::InvalidState));

    let start = ClientMessage::StartShare {
        source: ShareSource::Window,
        audio: ShareAudio::Silent,
    };
    alice.request(start).await.unwrap();
    let mut config = Rtc::builder().clear_codecs();
    config.codec_config().add_h264(
        screen_common::H264_PAYLOAD_TYPE.into(),
        Some(screen_common::H264_RTX_PAYLOAD_TYPE.into()),
        true,
        screen_common::H264_PROFILE_LEVEL_ID,
    );
    let mut rtc = config.build(Instant::now());
    let mut changes = rtc.sdp_api();
    let mut video = |role| {
        let mid = changes.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
        let mid = MediaId::new(mid.to_string()).unwrap();
        OfferedTrack { mid, role }
    };
    let tracks = vec![video(TrackRole::ShareFull), video(TrackRole::ShareLight)];
    let offer = changes.apply().unwrap().0.to_sdp_string();
    let screen = screen_offer(offer, tracks);
    assert_eq!(alice.request(screen).await, Err(ErrorCode::InvalidState));
}

/// F124: leaving voice closes the `screen` session (viewer as
/// sharer) and stops the share.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_screen_session_closes_when_leaving_voice() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, KBPS, true).await;
    let viewer = watch(&mut bob, alice.user_id).await;
    assert!(viewer.wait_until(MEDIA_WAIT, |s| s.frames.len() >= 5).await);

    bob.request(ClientMessage::LeaveVoice).await.unwrap();
    assert!(
        viewer.wait_until(MEDIA_WAIT, |stats| stats.closed).await,
        "viewer session still open"
    );
    alice.request(ClientMessage::LeaveVoice).await.unwrap();
    assert!(
        sharer.wait_until(MEDIA_WAIT, |stats| stats.closed).await,
        "sharer session still open"
    );
    // Back in voice without sharing, bob cannot reopen a session.
    let join = ClientMessage::JoinVoice {
        channel_id: server.lobby,
        self_voice: disvoice_protocol::SelfVoice::Open,
    };
    bob.request(join).await.unwrap();
    let (_, offer) = ScreenClient::start(&bob, Part::Viewer).await;
    assert_eq!(bob.request(offer).await, Err(ErrorCode::InvalidState));
}

/// Signaling of the `screen` session: on an open session, an
/// ICE candidate is accepted, an unreadable candidate gives
/// `malformed_message`, and at most 16 are accepted, as for voice.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn screen_ice_candidates_are_validated_and_bounded() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let sharer = share(&mut alice, KBPS, false).await;
    let candidate = |port: u16| ClientMessage::IceCandidate {
        session: MediaSession::Screen,
        candidate: IceCandidateLine::new(format!(
            "a=candidate:{port} 1 udp 2130706431 127.0.0.1 {port} typ host"
        ))
        .unwrap(),
    };
    let garbage = ClientMessage::IceCandidate {
        session: MediaSession::Screen,
        candidate: IceCandidateLine::new("n'importe quoi").unwrap(),
    };
    assert_eq!(
        alice.request(garbage).await,
        Err(ErrorCode::MalformedMessage)
    );
    // Server limit per session, the same as for voice.
    const MAX_CANDIDATES: u16 = 16;
    const FIRST_PORT: u16 = 41_000;
    for port in FIRST_PORT..FIRST_PORT + MAX_CANDIDATES {
        alice.request(candidate(port)).await.unwrap();
    }
    assert_eq!(
        alice.request(candidate(FIRST_PORT + MAX_CANDIDATES)).await,
        Err(ErrorCode::InvalidState)
    );
    sharer.stop().await;
}
