//! The rights lost while someone enters, shares or moves another (T265): the
//! new table and the request wait together in the queue of the voice task,
//! one before the other. In both orders nothing forbidden remains.

use disvoice_protocol::{ShareStopReason, VideoKind};

use super::moderation::{moved, start};
use super::*;
use crate::rights::voice_of;

/// Channel 5 where only the admins share.
fn closed_to_shares() -> Layout {
    let everyone = disvoice_protocol::PlaybackPolicy::Everyone;
    let admins = disvoice_protocol::SharePolicy::Admins;
    Layout {
        channels: vec![voice_of(5, admins, everyone)],
        ..Layout::default()
    }
}

/// F74, F107: whoever loses the channel at the moment they enter it is
/// refused, or leaves at once; demoted, deleted or unknown.
#[tokio::test]
async fn an_entry_never_outlives_the_right_to_it() {
    let restricted = VoiceLeaveReason::Restricted;
    let deleted = VoiceLeaveReason::Deleted;
    let demoted = || table_of(2, &roles(&[1]), layout());
    let gone = || table_of(2, &roles(&[]), Layout::default());
    let unknown = || table_of(2, &roles(&[])[1..], layout());
    for (table, reason) in [
        (demoted(), Some(restricted)),
        (gone(), Some(deleted)),
        (unknown(), None),
    ] {
        let (voice, _task, mut inboxes) = setup(&[1]).await;
        let enter = || voice.join(who(1), channel(7), SelfVoice::Open);
        // Both queued before the voice task runs.
        let (_, late) = tokio::join!(voice.follow(Arc::clone(&table)), enter());
        assert_eq!(late, Err(ErrorCode::NotFound), "{reason:?}");
        assert_eq!(voice.states().await.unwrap(), []);
        drop(voice);
        inboxes.clear();

        let (voice, _task, mut inboxes) = setup(&[1]).await;
        let enter = voice.join(who(1), channel(7), SelfVoice::Open);
        let (early, _) = tokio::join!(enter, voice.follow(table));
        assert_eq!(early, Ok(()), "{reason:?}");
        assert_eq!(voice.states().await.unwrap(), []);
        let left = loop {
            if let ServerMessage::VoiceLeft { reason, .. } = next_voice(&mut inboxes[0]).await {
                break reason;
            }
        };
        assert_eq!(left, reason.unwrap_or(restricted));
    }
}

/// F119: whoever loses the right to share at the moment they start is
/// refused, or stopped at once; still seated.
#[tokio::test]
async fn a_share_never_outlives_the_right_to_it() {
    let table = || table_of(2, &roles(&[1]), closed_to_shares());
    let (voice, _task, _inboxes) = setup(&[1]).await;
    join(&voice, 1, 5).await;
    let (_, late) = tokio::join!(voice.follow(table()), voice.video(start(who(1))));
    assert_eq!(late, Err(ErrorCode::Forbidden));
    assert_eq!(voice.snapshot().await.unwrap().videos().count(), 0);

    let (voice, _task, mut inboxes) = setup(&[1]).await;
    join(&voice, 1, 5).await;
    let (early, _) = tokio::join!(voice.video(start(who(1))), voice.follow(table()));
    assert_eq!(early, Ok(()));
    assert_eq!(voice.snapshot().await.unwrap().videos().count(), 0);
    assert_eq!(voice.states().await.unwrap().len(), 1);
    let reason = loop {
        if let ServerMessage::ShareStopped { reason, .. } = next_voice(&mut inboxes[0]).await {
            break reason;
        }
    };
    assert_eq!(reason, ShareStopReason::NotAllowed);
}

/// F119, F469: each kind of video follows its own right.
#[tokio::test]
async fn a_lost_right_stops_only_its_kind_of_video() {
    let (voice, _task, _inboxes) = setup(&[1]).await;
    join(&voice, 1, 5).await;
    voice.video(start(who(1))).await.unwrap();
    voice.video(VideoOrder::StartWebcam(who(1))).await.unwrap();
    let mut after = closed_to_shares();
    if let ChannelKind::Voice { webcam, .. } = &mut after.channels[0].kind {
        *webcam = disvoice_protocol::SharePolicy::Everyone;
    }
    voice.follow(table_of(2, &roles(&[1]), after)).await;
    let snapshot = voice.snapshot().await.unwrap();
    let kinds: Vec<_> = snapshot.videos().map(|(video, _)| video.kind).collect();
    assert_eq!(kinds, [VideoKind::Webcam]);
}

/// F110, F111: an admin demoted at the moment they act neither moves, kicks
/// nor removes anyone, whether their target exists or not.
#[tokio::test]
async fn a_demoted_admin_moves_nobody() {
    let (voice, _task, _inboxes) = setup(&[1]).await;
    join(&voice, 1, 5).await;
    let demoted = table_of(2, &roles(&[ADMIN]), layout());
    let remove = |id| Moderation::Remove {
        by: user(ADMIN),
        user: user(id),
    };
    let kick = Moderation::Kick {
        by: user(ADMIN),
        user: user(1),
    };
    let orders = [
        kick,
        moved(1, 6),
        moved(2, 6),
        moved(1, 99),
        remove(1),
        remove(2),
    ];
    voice.follow(demoted).await;
    for order in orders {
        let refused = voice.moderate(order).await;
        assert_eq!(refused, Err(ErrorCode::Forbidden));
    }
    assert_eq!(voice.states().await.unwrap(), vec![seat(1, 5)]);
}
