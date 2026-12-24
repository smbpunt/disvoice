//! Versions wanted from a sharer (F468) and change of a share (F456), as the
//! voice task announces them.

use disvoice_protocol::{
    ShareAudio, ShareInfo, ShareSource, ShareStopReason, VideoEvent, VideoKind, VideoSlot,
    VideoVersion, VideoView, VideoViews, ViewAudio, ViewMark, ViewVersion,
};

use super::*;
use crate::voice::versions::LINGER;

/// Full view of the share of `sharer`.
pub(super) fn full_view(sharer: u64) -> VideoView {
    VideoView {
        slot: VideoSlot::FIRST,
        mark: ViewMark(1),
        user_id: user(sharer),
        kind: VideoKind::Share,
        version: ViewVersion::Full,
        audio: ViewAudio::On,
    }
}

async fn watch(voice: &VoiceHandle, viewer: u64, views: Vec<VideoView>) {
    let views = VideoViews::new(views).unwrap();
    voice
        .share(ShareOrder::SetViews(who(viewer), views))
        .await
        .unwrap();
}

/// Next videos message; the others are skipped.
async fn next_video(inbox: &mut mpsc::Receiver<ServerMessage>) -> VideoEvent {
    loop {
        if let ServerMessage::Video(event) = next_voice(inbox).await {
            return event;
        }
    }
}

async fn next_versions(inbox: &mut mpsc::Receiver<ServerMessage>) -> Vec<VideoVersion> {
    match next_video(inbox).await {
        VideoEvent::VideoVersionsWanted { kind, versions } => {
            assert_eq!(kind, VideoKind::Share);
            versions.as_slice().to_vec()
        }
        other => panic!("versions expected: {other:?}"),
    }
}

/// Users 1 to 3 in channel 5, user 1 sharing their screen without sound.
async fn sharing() -> (VoiceHandle, VoiceTask, Vec<mpsc::Receiver<ServerMessage>>) {
    let (voice, task, inboxes) = setup(&[1, 2, 3]).await;
    for id in 1..=3 {
        let seated = voice.join(who(id), channel(5), SelfVoice::Open).await;
        seated.unwrap();
    }
    let start = ShareOrder::Start {
        who: who(1),
        channel: channel(5),
        source: ShareSource::Screen,
        audio: ShareAudio::Silent,
    };
    voice.share(start).await.unwrap();
    (voice, task, inboxes)
}

/// F468: the sharer learns the versions someone receives, and nobody else
/// does; a version is withdrawn 2 seconds after its last viewer, paused ones
/// (F465) not counted.
#[tokio::test(start_paused = true)]
async fn the_sharer_learns_the_versions_someone_receives() {
    let (voice, _task, mut inboxes) = sharing().await;
    let light = VideoView {
        version: ViewVersion::Light,
        ..full_view(1)
    };
    let paused = VideoView {
        version: ViewVersion::Paused,
        audio: ViewAudio::Off,
        ..full_view(1)
    };
    let (full, both) = (
        vec![VideoVersion::Full],
        vec![VideoVersion::Full, VideoVersion::Light],
    );
    watch(&voice, 2, vec![full_view(1)]).await;
    assert_eq!(next_versions(&mut inboxes[0]).await, full);
    watch(&voice, 3, vec![light]).await;
    assert_eq!(next_versions(&mut inboxes[0]).await, both);
    let withdrawn = Instant::now();
    watch(&voice, 3, vec![paused]).await;
    assert_eq!(next_versions(&mut inboxes[0]).await, full);
    assert!(withdrawn.elapsed() >= LINGER);
    voice.leave(user(2), VoiceLeaveReason::Left).await.unwrap();
    assert_eq!(next_versions(&mut inboxes[0]).await, vec![]);
    for inbox in &mut inboxes[1..] {
        while let Ok(message) = inbox.try_recv() {
            assert!(!matches!(message, ServerMessage::Video(_)), "{message:?}");
        }
    }
}

/// F456: a share changes source in place; those who see the channel learn
/// it, the versions do not change.
#[tokio::test]
async fn a_share_is_updated_without_touching_its_viewers() {
    let (voice, _task, mut inboxes) = sharing().await;
    watch(&voice, 2, vec![full_view(1)]).await;
    next_versions(&mut inboxes[0]).await;
    let update = |id| ShareOrder::Update {
        who: who(id),
        source: ShareSource::Window,
        audio: ShareAudio::WithAudio,
    };
    voice.share(update(1)).await.unwrap();
    let share = ShareInfo {
        user_id: user(1),
        channel_id: channel(5),
        source: ShareSource::Window,
        audio: ShareAudio::WithAudio,
    };
    for inbox in &mut inboxes {
        let expected = VideoEvent::ShareUpdated { share };
        assert_eq!(next_video(inbox).await, expected);
    }
    assert_eq!(voice.snapshot().await.unwrap().shares, [share]);
    // The same again announces nothing.
    voice.share(update(1)).await.unwrap();
    let stop = ShareOrder::StopOne(user(1), ShareStopReason::Stopped);
    voice.share(stop).await.unwrap();
    let after = next_voice(&mut inboxes[0]).await;
    assert!(matches!(after, ServerMessage::ShareStopped { .. }));
    let refused = |id| voice.share(update(id));
    assert_eq!(refused(1).await, Err(ErrorCode::NotFound));
    assert_eq!(refused(9).await, Err(ErrorCode::InvalidState));
}
