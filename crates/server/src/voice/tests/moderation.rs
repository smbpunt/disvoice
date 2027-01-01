//! Voice moderation and announced shares, through the messages of the
//! voice task, without WebRTC client (F108, F110, F111, F118, F120, F124).

use disvoice_protocol::{
    ShareAudio, ShareEnd, ShareInfo, ShareSource, ShareStopReason, VideoViews,
};

use super::*;
use crate::voice::MuteRevisions;

/// `id` stops their own share.
pub(super) fn stop(id: u64) -> VideoOrder {
    VideoOrder::Stop {
        by: user(id),
        video: VideoId::share(user(id)),
        claimed: ShareEnd::Requested,
    }
}

/// The admin moves `id` to this channel.
pub(super) fn moved(id: u64, channel_id: u64) -> Moderation {
    Moderation::Move {
        by: user(ADMIN),
        user: user(id),
        channel: channel(channel_id),
    }
}

fn removed(id: u64) -> Moderation {
    let (by, user) = (user(ADMIN), user(id));
    Moderation::Remove { by, user }
}

pub(super) fn start(who: Participant) -> VideoOrder {
    VideoOrder::StartShare {
        who,
        source: ShareSource::Window,
        audio: ShareAudio::WithAudio,
    }
}

fn share(id: u64, channel_id: u64) -> ShareInfo {
    ShareInfo {
        user_id: user(id),
        channel_id: channel(channel_id),
        source: ShareSource::Window,
        audio: ShareAudio::WithAudio,
    }
}

/// F108: a muted user is announced to everyone, arrives with their icon, is announced
/// silent and can no longer signal that they speak; unmuted, they can
/// again.
#[tokio::test]
async fn muted_user_is_silenced_and_flagged() {
    let (voice, _task, mut inboxes) = setup(&[1, 2]).await;
    let revisions = MuteRevisions::default();
    let mute = |state| Moderation::Mute(user(1), state, revisions.next());
    voice
        .join(who(2), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    next_voice(&mut inboxes[1]).await;
    voice.moderate(mute(ServerMute::Muted)).await.unwrap();
    let changed = ServerMessage::ServerMuteChanged {
        user_id: user(1),
        state: ServerMute::Muted,
    };
    assert_eq!(next_voice(&mut inboxes[1]).await, changed);
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    let joined = ServerMessage::VoiceJoined {
        user_id: user(1),
        channel_id: channel(5),
        server_mute: ServerMute::Muted,
        self_voice: SelfVoice::Open,
        speech: disvoice_protocol::SpeechRight::Allowed,
        reason: disvoice_protocol::VoiceJoinReason::Joined,
    };
    assert_eq!(next_voice(&mut inboxes[1]).await, joined);
    let refused = voice.speaking(who(1), SpeakingState::Speaking).await;
    assert_eq!(refused, Err(ErrorCode::InvalidState));
    assert_eq!(
        voice.states().await.unwrap()[0].server_mute,
        ServerMute::Muted
    );
    voice.moderate(mute(ServerMute::Unmuted)).await.unwrap();
    assert_eq!(
        voice.speaking(who(1), SpeakingState::Speaking).await,
        Ok(())
    );
    voice.moderate(mute(ServerMute::Muted)).await.unwrap();
    let mut silenced = false;
    while !silenced {
        silenced = matches!(
            next_voice(&mut inboxes[1]).await,
            ServerMessage::SpeakingChanged {
                state: SpeakingState::Silent,
                ..
            }
        );
    }
}

/// F109: two admins act at the same time; the order written last in the
/// database prevails at the relay, even arrived first, and only it is
/// announced.
#[tokio::test]
async fn the_last_written_mute_wins_whatever_the_arrival_order() {
    let (voice, _task, mut inboxes) = setup(&[1, 2]).await;
    let revisions = MuteRevisions::default();
    let (first, second) = (revisions.next(), revisions.next());
    let order = |state, revision| Moderation::Mute(user(1), state, revision);
    voice
        .moderate(order(ServerMute::Muted, second))
        .await
        .unwrap();
    voice
        .moderate(order(ServerMute::Unmuted, first))
        .await
        .unwrap();
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    assert_eq!(
        voice.states().await.unwrap()[0].server_mute,
        ServerMute::Muted
    );
    let changed = ServerMessage::ServerMuteChanged {
        user_id: user(1),
        state: ServerMute::Muted,
    };
    assert_eq!(next_voice(&mut inboxes[1]).await, changed);
    assert!(matches!(
        next_voice(&mut inboxes[1]).await,
        ServerMessage::VoiceJoined { .. }
    ));
}

/// F110, F111, F124: moved, the user leaves, arrives and is
/// notified of it; removed, they leave; their share stops each time.
#[tokio::test]
async fn moved_and_removed_users_leave_with_their_share() {
    let (voice, _task, mut inboxes) = setup(&[1, 2]).await;
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    voice.video(start(who(1))).await.unwrap();
    let order = |channel_id| moved(1, channel_id);
    assert_eq!(voice.moderate(order(5)).await, Err(ErrorCode::InvalidState));
    voice.moderate(order(6)).await.unwrap();
    let mut seen = Vec::new();
    while seen.len() < 6 {
        seen.push(next_voice(&mut inboxes[0]).await);
    }
    assert_eq!(
        seen[2..],
        [
            ServerMessage::VoiceMoved {
                channel_id: channel(6),
            },
            ServerMessage::ShareStopped {
                user_id: user(1),
                channel_id: channel(5),
                reason: ShareStopReason::LeftVoice,
            },
            ServerMessage::VoiceLeft {
                user_id: user(1),
                channel_id: channel(5),
                reason: VoiceLeaveReason::Moved,
            },
            ServerMessage::VoiceJoined {
                user_id: user(1),
                channel_id: channel(6),
                server_mute: ServerMute::Unmuted,
                self_voice: SelfVoice::Open,
                speech: disvoice_protocol::SpeechRight::Allowed,
                reason: disvoice_protocol::VoiceJoinReason::Moved,
            },
        ]
    );
    voice.moderate(removed(1)).await.unwrap();
    assert!(voice.states().await.unwrap().is_empty());
    let again = voice.moderate(removed(1)).await;
    assert_eq!(again, Err(ErrorCode::InvalidState));
    assert_eq!(voice.moderate(order(6)).await, Err(ErrorCode::InvalidState));
}

/// F118: at most 3 shares per channel, one per user, outside voice
/// refused; F120: one watches the shares of their channel only.
#[tokio::test]
async fn shares_follow_their_limits() {
    let (voice, _task, _inboxes) = setup(&[1, 2, 3, 4, 5]).await;
    for id in 1..=4 {
        voice
            .join(who(id), channel(5), SelfVoice::Open)
            .await
            .unwrap();
    }
    voice
        .join(who(5), channel(6), SelfVoice::Open)
        .await
        .unwrap();
    for id in 1..=3 {
        voice.video(start(who(id))).await.unwrap();
    }
    assert_eq!(
        voice.video(start(who(4))).await,
        Err(ErrorCode::ShareLimitReached)
    );
    assert_eq!(
        voice.video(start(who(1))).await,
        Err(ErrorCode::InvalidState)
    );
    // Another channel has its own limit; outside voice, nobody shares.
    assert_eq!(voice.video(start(who(5))).await, Ok(()));
    voice.video(stop(5)).await.unwrap();
    let outside = voice.video(start(who(6))).await;
    assert_eq!(outside, Err(ErrorCode::InvalidState), "outside voice");
    let watch = |spectator, sharer| {
        let views = VideoViews::new(vec![super::versions::full_view(sharer)]).unwrap();
        VideoOrder::SetViews(who(spectator), views)
    };
    assert_eq!(voice.video(watch(4, 1)).await, Ok(()));
    assert_eq!(voice.video(watch(5, 1)).await, Ok(()), "ignored");
    assert_eq!(voice.video(watch(9, 1)).await, Err(ErrorCode::InvalidState));
    let snapshot = voice.snapshot().await.unwrap();
    assert_eq!(snapshot.shares, [share(1, 5), share(2, 5), share(3, 5)]);
    assert_eq!(voice.video(stop(4)).await, Err(ErrorCode::NotFound));
    voice.video(stop(1)).await.unwrap();
    voice.video(start(who(4))).await.unwrap();
}

/// F110: the invitation is set by the successful move, before the
/// messages of the reserved channel; when leaving it, the guest receives the
/// layout without this channel.
#[tokio::test]
async fn guest_receives_its_reserved_channel_until_it_leaves() {
    let (voice, _task, mut inboxes) = setup(&[1]).await;
    voice.follow(table_of(2, &roles(&[1]), layout())).await;
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    next_voice(&mut inboxes[0]).await;
    voice.moderate(moved(1, 7)).await.unwrap();
    let mut seen = Vec::new();
    while seen.len() < 3 {
        seen.push(next_voice(&mut inboxes[0]).await);
    }
    assert!(matches!(seen[0], ServerMessage::VoiceMoved { .. }));
    assert!(
        matches!(seen[2], ServerMessage::VoiceJoined { channel_id, .. } if channel_id == channel(7))
    );
    voice.moderate(removed(1)).await.unwrap();
    let left = ServerMessage::VoiceLeft {
        user_id: user(1),
        channel_id: channel(7),
        reason: VoiceLeaveReason::Removed,
    };
    assert_eq!(next_voice(&mut inboxes[0]).await, left);
    assert_eq!(layout_ids(next_voice(&mut inboxes[0]).await), [5, 6]);
}

/// F110: a refused move (target left voice in the meantime, or
/// already in this channel) neither sets nor removes an invitation.
#[tokio::test]
async fn a_refused_move_changes_no_invitation() {
    let (voice, _task, mut inboxes) = setup(&[1, 2]).await;
    voice.follow(table_of(2, &roles(&[1]), layout())).await;
    let refused = voice.moderate(moved(1, 7)).await;
    assert_eq!(refused, Err(ErrorCode::InvalidState), "outside voice");
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    voice.moderate(moved(1, 7)).await.unwrap();
    let again = voice.moderate(moved(1, 7)).await;
    assert_eq!(
        again,
        Err(ErrorCode::InvalidState),
        "already in this channel"
    );
    // Still invited: they receive the arrival of another in channel 7.
    voice
        .join(who(2), channel(7), SelfVoice::Open)
        .await
        .unwrap();
    let mut joined = false;
    while !joined {
        let message = next_voice(&mut inboxes[0]).await;
        assert!(
            !matches!(message, ServerMessage::LayoutChanged { .. }),
            "invitation removed"
        );
        joined =
            matches!(message, ServerMessage::VoiceJoined { user_id, .. } if user_id == user(2));
    }
}

/// F110: two moves in a row of the same member, first into the
/// reserved channel then elsewhere: they end up seated elsewhere, without invitation.
#[tokio::test]
async fn successive_moves_leave_no_seated_guest_without_invitation() {
    let (voice, _task, mut inboxes) = setup(&[1]).await;
    voice.follow(table_of(2, &roles(&[1]), layout())).await;
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    voice.moderate(moved(1, 7)).await.unwrap();
    voice.moderate(moved(1, 6)).await.unwrap();
    let mut layout = None;
    while layout.is_none() {
        let message = next_voice(&mut inboxes[0]).await;
        if matches!(message, ServerMessage::LayoutChanged { .. }) {
            layout = Some(layout_ids(message));
        }
    }
    assert_eq!(layout.unwrap(), [5, 6]);
    assert_eq!(voice.states().await.unwrap(), [seat(1, 6)]);
}

fn layout_ids(message: ServerMessage) -> Vec<u64> {
    let ServerMessage::LayoutChanged { channels, .. } = message else {
        panic!("layout expected: {message:?}");
    };
    channels.iter().map(|channel| channel.id.get()).collect()
}
