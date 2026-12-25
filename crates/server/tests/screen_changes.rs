//! What a watched share goes through, end to end on a real server: change of
//! source (F456), viewer who loses pictures, still source whose key frame is
//! lost (F468), slot that changes line, session closed by its client.

mod common;
mod screen_common;
mod voice_common;

use std::time::{Duration, Instant};

use disvoice_protocol::{
    ClientMessage, ErrorCode, LIGHT_SHARE_SIZE, ServerMessage, ShareAudio, ShareSource, TrackRole,
    VideoEvent, VideoRequest, VideoSlot, VideoVersion, VideoView, ViewMark, ViewVersion,
};
use screen_common::frames::Stats;
use screen_common::sharing::Track;
use screen_common::{
    KBPS, MEDIA_WAIT, Network, Part, ScreenClient, Sharing, assert_no_screen_signaling, seated,
    share, share_as, watch,
};
use str0m::media::{Direction, MediaKind};
use voice_common::{Member, full_view, set_views, start};

fn update(source: ShareSource, audio: ShareAudio) -> ClientMessage {
    ClientMessage::Video(VideoRequest::UpdateShare { source, audio })
}

/// F456: the source and the sound of a share change in place: those who see
/// the channel learn it, and the viewer, who does nothing, keeps receiving
/// without a gap; the sound comes with its announcement.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_changes_source_without_its_viewers_doing_anything() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let mut outside = Member::connect(&server, "dehors").await;
    let window = update(ShareSource::Window, ShareAudio::WithAudio);
    let answer = alice.request(window.clone()).await;
    assert_eq!(answer, Err(ErrorCode::NotFound), "nothing shared");
    let answer = outside.request(window.clone()).await;
    assert_eq!(answer, Err(ErrorCode::InvalidState), "outside voice");

    // Announced silent, though the client already sends its sound.
    let sharer = share(&mut alice, KBPS, true).await;
    let silent = update(ShareSource::Screen, ShareAudio::Silent);
    alice.request(silent).await.unwrap();
    let viewer = watch(&mut bob, alice.user_id).await;
    let enough = |stats: &Stats| stats.frames.len() >= 30;
    assert!(viewer.wait_until(MEDIA_WAIT, enough).await);
    assert!(viewer.snapshot().audio.is_empty());

    alice.request(window).await.unwrap();
    for member in [&mut bob, &mut outside] {
        let changed = |message: &ServerMessage| {
            let ServerMessage::Video(VideoEvent::ShareUpdated { share }) = message else {
                return false;
            };
            share.source == ShareSource::Window && share.audio == ShareAudio::WithAudio
        };
        member.expect(changed).await;
    }
    let heard = |stats: &Stats| stats.audio.len() >= 25;
    assert!(viewer.wait_until(MEDIA_WAIT, heard).await);
    assert_no_screen_signaling(&mut bob).await;
    let stats = viewer.stop().await;
    for pair in stats.frames.windows(2) {
        assert_eq!(pair[1].sequence, pair[0].sequence + 1, "{pair:?}");
    }
    sharer.stop().await;
}

/// F468: a viewer who keeps losing pictures recovers by key frames, at most
/// one every 2 seconds, and the other viewers lose nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_viewer_losing_pictures_does_not_disturb_the_others() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let mut carol = seated(&server, "carole", server.lobby).await;
    let sharer = share(&mut alice, KBPS, true).await;
    let healthy = watch(&mut bob, alice.user_id).await;
    let lossy = watch(&mut carol, alice.user_id).await;
    let started = |stats: &Stats| stats.frames.len() >= 10;
    assert!(healthy.wait_until(MEDIA_WAIT, started).await);
    assert!(lossy.wait_until(MEDIA_WAIT, started).await);

    let before = sharer.snapshot().keyframe_requests;
    let start = Instant::now();
    lossy.suffer(Network::Lossy(60));
    let seconds = 7;
    tokio::time::sleep(Duration::from_secs(seconds)).await;
    let requests = sharer.snapshot().keyframe_requests - before;
    let most = start.elapsed().as_secs() / 2 + 1;
    assert!((2..=most).contains(&requests), "{requests} requests");
    let stats = lossy.stop().await;
    let late = |frame: &&_| {
        let frame: &screen_common::frames::Received = frame;
        frame.at > start + Duration::from_secs(1)
    };
    let lost = stats.frames.iter().filter(late);
    assert!(lost.clone().any(|frame| !frame.decodable));
    assert!(lost.clone().any(|frame| frame.keyframe), "it recovers");

    let stats = healthy.stop().await;
    for pair in stats.frames.windows(2) {
        assert_eq!(pair[1].sequence, pair[0].sequence + 1, "{pair:?}");
    }
    assert!(stats.frames.len() as u64 >= seconds * 25);
    sharer.stop().await;
}

/// F468: a still source repeats one picture per second; its viewer obtains a
/// picture even if the first key frame is lost, on arrival as well as on a
/// change of version.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_still_source_shows_even_if_its_first_keyframe_is_lost() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    // Frames of 8 kB, one per second.
    let still = Sharing {
        light: Some(Track::new(LIGHT_SHARE_SIZE, 1, 16)),
        ..Sharing::full(1, 66)
    };
    let sharer = share_as(&mut alice, still).await;
    let full = full_view(alice.user_id);
    let light = VideoView {
        version: ViewVersion::Light,
        ..full
    };
    bob.request(set_views(&[full])).await.unwrap();
    let (viewer, offer) = ScreenClient::start(&bob, Part::Viewer).await;
    let loses_first = Network::LosesStart(Duration::from_millis(500));
    viewer.suffer(loses_first);
    viewer.negotiate(&mut bob, offer).await;
    for (view, version) in [(full, VideoVersion::Full), (light, VideoVersion::Light)] {
        viewer.suffer(loses_first);
        bob.request(set_views(&[view])).await.unwrap();
        let shown = |stats: &Stats| {
            let mut frames = stats.frames.iter();
            frames.any(|frame| frame.version == version && frame.decodable)
        };
        // One second for the key frame that is lost, one for the picture that
        // reveals it, one for the new key frame; and the start of the session.
        let limit = Duration::from_secs(5);
        assert!(viewer.wait_until(limit, shown).await, "{version:?}");
    }
    let stats = viewer.stop().await;
    for version in [VideoVersion::Full, VideoVersion::Light] {
        let mut frames = stats.frames.iter();
        let first = frames.find(|frame| frame.version == version).unwrap();
        assert!(!first.keyframe, "the first key frame was not lost");
    }
    let sent = sharer.stop().await;
    assert!(sent.keyframe_requests >= 2 && sent.light_requests >= 2);
}

/// A slot that moves to another line of the session starts there from a key
/// frame: the new track knows nothing of the previous one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_slot_that_changes_line_restarts_from_a_keyframe() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, KBPS, false).await;
    let viewer = watch(&mut bob, alice.user_id).await;
    let started = |stats: &Stats| stats.frames.len() >= 10;
    assert!(viewer.wait_until(MEDIA_WAIT, started).await);
    let slot = VideoSlot::FIRST;
    let stopped = vec![TrackRole::View { slot }];
    let added = [(MediaKind::Video, Direction::RecvOnly)];
    viewer.replace_tracks(&mut bob, stopped, &added).await;
    let before = viewer.snapshot().frames[0].line;
    let moved = |stats: &Stats| {
        let frames = stats.frames.iter();
        frames.filter(|frame| frame.line != before).count() >= 10
    };
    assert!(viewer.wait_until(MEDIA_WAIT, moved).await);
    let stats = viewer.stop().await;
    let undecodable = stats.frames.iter().find(|frame| !frame.decodable);
    assert!(undecodable.is_none(), "{undecodable:?}");
    sharer.stop().await;
}

/// A session closed by its client is forgotten at once: a view asks for no
/// key frame on its behalf, and is served as soon as a new session opens.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_closed_by_its_client_is_forgotten() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, KBPS, false).await;
    let viewer = watch(&mut bob, alice.user_id).await;
    let started = |stats: &Stats| stats.frames.len() >= 10;
    assert!(viewer.wait_until(MEDIA_WAIT, started).await);
    viewer.stop().await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let before = sharer.snapshot().keyframe_requests;
    let renewed = VideoView {
        mark: ViewMark(2),
        ..full_view(alice.user_id)
    };
    bob.request(set_views(&[renewed])).await.unwrap();
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(sharer.snapshot().keyframe_requests, before);
    let viewer = ScreenClient::open(&mut bob, Part::Viewer).await;
    assert!(viewer.wait_until(MEDIA_WAIT, started).await);
    assert!(viewer.snapshot().frames[0].keyframe);
    viewer.stop().await;
    sharer.stop().await;
}
