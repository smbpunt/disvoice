//! Webcams (F470, F476) and viewers of a share (F460), as the voice task
//! announces them.

use disvoice_protocol::{
    ShareStopReason, VideoEvent, VideoKind, VideoView, ViewAudio, ViewVersion, WebcamsPerChannel,
};

use super::versions::{full_view, sharing, watch};
use super::*;

/// Messages already on their way to this session, those of arrivals and of
/// versions aside.
async fn received(inbox: &mut mpsc::Receiver<ServerMessage>) -> Vec<ServerMessage> {
    tokio::time::sleep(Duration::from_millis(50)).await;
    let mut messages = Vec::new();
    while let Ok(message) = inbox.try_recv() {
        let aside = matches!(
            message,
            ServerMessage::UserConnected { .. }
                | ServerMessage::VoiceJoined { .. }
                | ServerMessage::Video(VideoEvent::VideoVersionsWanted { .. })
        );
        if !aside {
            messages.push(message);
        }
    }
    messages
}

fn start_webcam(id: u64) -> VideoOrder {
    VideoOrder::StartWebcam {
        who: who(id),
        channel: channel(5),
    }
}

fn watchers(ids: &[u64]) -> ServerMessage {
    ServerMessage::Video(VideoEvent::ShareWatchers {
        user_id: user(1),
        watchers: ids.iter().map(|id| user(*id)).collect(),
    })
}

/// F457, F476: whoever leaves stops their share and their webcam, in this
/// order and before their departure, and each only once.
#[tokio::test(start_paused = true)]
async fn a_departure_stops_every_video_first() {
    let (voice, _task, mut inboxes) = sharing().await;
    voice.video(start_webcam(1)).await.unwrap();
    let started = ServerMessage::Video(VideoEvent::WebcamStarted {
        user_id: user(1),
        channel_id: channel(5),
    });
    let mut seen = received(&mut inboxes[1]).await;
    assert_eq!(seen.pop(), Some(started));
    voice.leave(user(1), VoiceLeaveReason::Left).await.unwrap();
    let (user_id, channel_id) = (user(1), channel(5));
    let reason = ShareStopReason::LeftVoice;
    assert_eq!(
        received(&mut inboxes[1]).await,
        [
            ServerMessage::ShareStopped {
                user_id,
                channel_id,
                reason,
            },
            ServerMessage::Video(VideoEvent::WebcamStopped {
                user_id,
                channel_id,
                reason,
            }),
            ServerMessage::VoiceLeft {
                user_id,
                channel_id,
                reason: VoiceLeaveReason::Left,
            },
        ]
    );
    let snapshot = voice.snapshot().await.unwrap();
    assert_eq!(snapshot.videos().count(), 0);
}

/// F470: a lowered number turns off nothing and refuses the next ones; a
/// webcam is announced only from the channel where its right was checked.
#[tokio::test]
async fn a_lowered_number_of_webcams_refuses_the_next_ones() {
    let (voice, _task, _inboxes) = sharing().await;
    for id in [1, 2] {
        voice.video(start_webcam(id)).await.unwrap();
    }
    let lowered = VideoLimits {
        webcams_per_channel: WebcamsPerChannel::new(1).unwrap(),
        ..VideoLimits::default()
    };
    voice.set_video_limits(lowered).await.unwrap();
    assert_eq!(voice.snapshot().await.unwrap().webcams.len(), 2);
    let refused = voice.video(start_webcam(3)).await;
    assert_eq!(refused, Err(ErrorCode::WebcamLimitReached));
    let elsewhere = VideoOrder::StartWebcam {
        who: who(3),
        channel: channel(6),
    };
    let refused = voice.video(elsewhere).await;
    assert_eq!(refused, Err(ErrorCode::InvalidState), "not seated there");
}

/// F460: the sharer learns each change of who watches, not of how; nobody at
/// the start and at the end goes without saying. A webcam has no list.
#[tokio::test(start_paused = true)]
async fn the_sharer_learns_who_watches() {
    let (voice, _task, mut inboxes) = sharing().await;
    voice.video(start_webcam(1)).await.unwrap();
    assert!(!received(&mut inboxes[0]).await.contains(&watchers(&[])));
    let paused = VideoView {
        version: ViewVersion::Paused,
        audio: ViewAudio::Off,
        ..full_view(1)
    };
    watch(&voice, 3, vec![full_view(1)]).await;
    watch(&voice, 2, vec![full_view(1)]).await;
    watch(&voice, 3, vec![paused]).await;
    let seen = received(&mut inboxes[0]).await;
    assert_eq!(seen, [watchers(&[3]), watchers(&[2, 3])]);
    let webcam = VideoView {
        slot: disvoice_protocol::VideoSlot::new(3).unwrap(),
        kind: VideoKind::Webcam,
        audio: ViewAudio::Off,
        ..full_view(1)
    };
    watch(&voice, 3, vec![webcam]).await;
    voice.leave(user(2), VoiceLeaveReason::Left).await.unwrap();
    let seen = received(&mut inboxes[0]).await;
    assert_eq!(seen.first(), Some(&watchers(&[2])));
    assert_eq!(seen.last(), Some(&watchers(&[])));

    // Another share starts from nobody.
    watch(&voice, 3, vec![full_view(1)]).await;
    let stop = VideoOrder::StopOne(VideoId::share(user(1)), ShareStopReason::Stopped);
    voice.video(stop).await.unwrap();
    let seen = received(&mut inboxes[0]).await;
    assert_eq!(seen[0], watchers(&[3]));
    assert!(matches!(seen[1..], [ServerMessage::ShareStopped { .. }]));
    voice
        .video(super::moderation::start(who(1), 5))
        .await
        .unwrap();
    watch(&voice, 3, vec![full_view(1)]).await;
    let seen = received(&mut inboxes[0]).await;
    assert_eq!(seen.last(), Some(&watchers(&[3])));
}

/// F460: a session that just received its whole state receives the lists that
/// are for it, and only it does.
#[tokio::test(start_paused = true)]
async fn the_lists_are_told_again_to_one_reader() {
    let (voice, _task, mut inboxes) = sharing().await;
    voice.tell_watchers(user(1)).await.unwrap();
    watch(&voice, 2, vec![full_view(1)]).await;
    for inbox in &mut inboxes {
        received(inbox).await;
    }
    for reader in 1..=3 {
        voice.tell_watchers(user(reader)).await.unwrap();
    }
    voice.snapshot().await.unwrap();
    assert_eq!(received(&mut inboxes[0]).await, [watchers(&[2])]);
    for inbox in &mut inboxes[1..] {
        assert!(received(inbox).await.is_empty());
    }
    // Nothing to say of a share without viewer.
    watch(&voice, 2, vec![]).await;
    received(&mut inboxes[0]).await;
    voice.tell_watchers(user(1)).await.unwrap();
    voice.snapshot().await.unwrap();
    assert!(received(&mut inboxes[0]).await.is_empty());
}
