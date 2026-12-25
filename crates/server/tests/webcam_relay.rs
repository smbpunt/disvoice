//! Webcams relayed end to end on a real server (F457, F468, F470, F476): next
//! to the share of the same person, eight at once, across a cut of the
//! `screen` session. Their limits: `webcam_limits.rs`.

mod common;
mod screen_common;
mod video_common;
mod voice_common;

use std::time::Duration;

use disvoice_protocol::{
    ClientMessage, ErrorCode, LIGHT_FRAME_RATE, LIGHT_WEBCAM_SIZE, ServerMessage, VideoEvent,
    VideoKind, VideoSlot, VideoVersion, VideoView, ViewMark, ViewVersion,
};
use screen_common::frames::Received;
use screen_common::scene::{receives, receives_nothing};
use screen_common::sharing::Track;
use screen_common::{MEDIA_WAIT, Part, ScreenClient, Sharing, share_as};
use video_common::{received, seated, start_webcam, state_seen, stop_webcam};
use voice_common::{Member, full_view, set_views, start, webcam_view};

const P720: (u32, u32) = (1280, 720);

/// Numbers follow one another from a key frame on.
fn assert_unbroken(frames: &[Received]) {
    assert!(frames[0].keyframe, "{:?}", frames[0]);
    for pair in frames.windows(2) {
        assert_eq!(pair[1].sequence, pair[0].sequence + 1, "{pair:?}");
    }
}

/// Waits until this viewer has received 20 more frames on this slot.
async fn receives_on(viewer: &ScreenClient, slot: u64) {
    let before = viewer.snapshot().on_slot(slot).len();
    let enough = viewer
        .wait_until(MEDIA_WAIT, |stats| stats.on_slot(slot).len() >= before + 20)
        .await;
    assert!(enough, "nothing on slot {slot}");
}

/// F457: a share and a webcam of a same person, on a single session, reach the
/// viewer each on its slot; stopping one, then starting it again, does not
/// make the other lose a picture.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_and_a_webcam_go_together() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let alice_id = alice.user_id;
    let both = Sharing {
        along: Some(Track::new(P720, 30, 500)),
        ..Sharing::full(30, 1000)
    };
    let sender = share_as(&mut alice, both).await;
    let views = [full_view(alice_id), webcam_view(alice_id)];
    bob.request(set_views(&views)).await.unwrap();
    let viewer = ScreenClient::open(&mut bob, Part::Everything).await;
    receives_on(&viewer, 0).await;
    receives_on(&viewer, 3).await;

    alice.request(stop_webcam(alice_id)).await.unwrap();
    receives_on(&viewer, 0).await;
    let webcam = viewer.snapshot().on_slot(3);
    receives_on(&viewer, 0).await;
    assert_eq!(viewer.snapshot().on_slot(3).len(), webcam.len(), "off");
    assert_unbroken(&webcam);
    assert_unbroken(&viewer.snapshot().on_slot(0));

    alice.request(start_webcam()).await.unwrap();
    bob.request(set_views(&views)).await.unwrap();
    receives_on(&viewer, 3).await;
    let stop_share = ClientMessage::StopShare { user_id: alice_id };
    alice.request(stop_share).await.unwrap();
    receives_on(&viewer, 3).await;
    let stats = viewer.stop().await;
    assert_unbroken(&stats.on_slot(0));
    assert_unbroken(&stats.on_slot(3)[webcam.len()..]);
    for (slot, kind) in [(0, VideoKind::Share), (3, VideoKind::Webcam)] {
        assert!(stats.on_slot(slot).iter().all(|frame| frame.kind == kind));
    }
    sender.stop().await;
}

/// Next versions wanted from `member`, and of which video.
async fn next_wanted(member: &mut Member) -> (VideoKind, Vec<VideoVersion>) {
    let wanted = |message: &ServerMessage| {
        matches!(
            message,
            ServerMessage::Video(VideoEvent::VideoVersionsWanted { .. })
        )
    };
    match member.expect(wanted).await {
        ServerMessage::Video(VideoEvent::VideoVersionsWanted { kind, versions }) => {
            (kind, versions.as_slice().to_vec())
        }
        _ => unreachable!(),
    }
}

/// F468: each viewer receives the version of the webcam that they ask for, and
/// its owner learns which ones are wanted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_viewer_receives_their_version_of_a_webcam() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let sending = Sharing {
        light: Some(Track::new(LIGHT_WEBCAM_SIZE, LIGHT_FRAME_RATE, 250)),
        ..Sharing::webcam(30, 1000)
    };
    let sender = share_as(&mut alice, sending).await;
    let mut viewers = Vec::new();
    let mut expected = Vec::new();
    for (name, version, asked) in [
        ("bob", VideoVersion::Full, ViewVersion::Full),
        ("carole", VideoVersion::Light, ViewVersion::Light),
    ] {
        let mut member = seated(&server, name, server.lobby).await;
        let view = VideoView {
            version: asked,
            ..webcam_view(alice.user_id)
        };
        member.request(set_views(&[view])).await.unwrap();
        expected.push(version);
        let (kind, versions) = next_wanted(&mut alice).await;
        assert_eq!(kind, VideoKind::Webcam);
        assert_eq!(versions, expected);
        let client = ScreenClient::open(&mut member, Part::WebcamViewer).await;
        viewers.push((member, client, version));
    }
    for (_, client, version) in viewers {
        receives(&client, 20).await;
        let frames = client.stop().await.frames;
        assert_unbroken(&frames);
        assert!(frames.iter().all(|frame| frame.version == version));
    }
    sender.stop().await;
}

/// F470: a client receives eight webcams at once, each on its slot.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn eight_webcams_are_watched_at_once() {
    let server = start().await;
    let mut senders = Vec::new();
    for index in 1..=8 {
        let mut member = seated(&server, &format!("membre{index}"), server.lobby).await;
        let client = share_as(&mut member, Sharing::webcam(30, 300)).await;
        senders.push((member, client));
    }
    let mut bob = seated(&server, "bob", server.lobby).await;
    let views: Vec<VideoView> = (3u8..)
        .zip(&senders)
        .map(|(slot, (member, _))| VideoView {
            slot: VideoSlot::new(u64::from(slot)).unwrap(),
            mark: ViewMark(slot),
            ..webcam_view(member.user_id)
        })
        .collect();
    bob.request(set_views(&views)).await.unwrap();
    let viewer = ScreenClient::open(&mut bob, Part::Everything).await;
    for view in &views {
        receives_on(&viewer, view.slot.get()).await;
    }
    let stats = viewer.stop().await;
    for view in &views {
        let frames = stats.on_slot(view.slot.get());
        assert!(frames.iter().all(|frame| {
            frame.sharer == view.user_id.get()
                && frame.kind == VideoKind::Webcam
                && frame.mark == Some(view.mark)
        }));
    }
    for (_, client) in senders {
        client.stop().await;
    }
}

/// F476: a cut of the video session alone turns nothing off; the webcam goes
/// on with the next session. Off, it gives no right to open one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cut_of_the_video_session_leaves_the_webcam_on() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let alice_id = alice.user_id;
    let sending = Sharing::webcam(30, 1000);
    let part = Part::Sharer {
        user: alice_id.get(),
        sharing: sending,
    };
    let (_, offer) = ScreenClient::start(&alice, part).await;
    assert_eq!(alice.request(offer).await, Err(ErrorCode::InvalidState));

    let sender = share_as(&mut alice, sending).await;
    bob.request(set_views(&[webcam_view(alice_id)]))
        .await
        .unwrap();
    let viewer = ScreenClient::open(&mut bob, Part::WebcamViewer).await;
    receives(&viewer, 20).await;
    received(&mut alice).await;
    sender.stop().await;
    receives_nothing(&viewer).await;
    assert_eq!(state_seen(&server).await.webcams.len(), 1, "still on");
    let stopped = |message: &ServerMessage| {
        matches!(
            message,
            ServerMessage::Video(VideoEvent::WebcamStopped { .. })
        )
    };
    assert!(!received(&mut alice).await.iter().any(stopped));

    let before = viewer.snapshot().frames.len();
    let sender = ScreenClient::open(&mut alice, part).await;
    receives(&viewer, 20).await;
    assert!(viewer.snapshot().frames[before].keyframe);
    alice.request(stop_webcam(alice_id)).await.unwrap();
    receives_nothing(&viewer).await;
    sender.stop().await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (_, offer) = ScreenClient::start(&alice, part).await;
    assert_eq!(alice.request(offer).await, Err(ErrorCode::InvalidState));
    viewer.stop().await;
}
