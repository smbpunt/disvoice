//! Modération vocale et partages annoncés, par les messages de la tâche du
//! vocal, sans client WebRTC (F108, F110, F111, F118, F120, F124).

use disvoice_protocol::{ShareAudio, ShareInfo, ShareSource, ShareStopReason};

use super::*;
use crate::voice::MuteRevisions;

fn start(who: Participant, channel_id: u64) -> ShareOrder {
    ShareOrder::Start {
        who,
        channel: channel(channel_id),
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

/// F108 : un coupé est annoncé à tous, arrive avec son icône, est annoncé
/// silencieux et ne peut plus signaler qu'il parle ; rétabli, il le peut
/// de nouveau.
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

/// F109 : deux admins agissent en même temps ; l'ordre écrit en dernier en
/// base l'emporte au relais, même arrivé en premier, et seul lui est
/// annoncé.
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

/// F110, F111, F124 : déplacé, l'utilisateur part, arrive et en est
/// prévenu ; sorti, il part ; son partage s'arrête à chaque fois.
#[tokio::test]
async fn moved_and_removed_users_leave_with_their_share() {
    let (voice, _task, mut inboxes) = setup(&[1, 2]).await;
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    voice.share(start(who(1), 5)).await.unwrap();
    let order = |channel_id| Moderation::Move {
        user: user(1),
        channel: channel(channel_id),
        guest: false,
    };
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
                reason: disvoice_protocol::VoiceJoinReason::Moved,
            },
        ]
    );
    voice.moderate(Moderation::Remove(user(1))).await.unwrap();
    assert!(voice.states().await.unwrap().is_empty());
    let again = voice.moderate(Moderation::Remove(user(1))).await;
    assert_eq!(again, Err(ErrorCode::InvalidState));
    assert_eq!(voice.moderate(order(6)).await, Err(ErrorCode::InvalidState));
}

/// F118 : 3 partages au plus par canal, un par utilisateur, hors vocal
/// refusé ; F120 : on ne regarde qu'un partage de son canal.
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
        voice.share(start(who(id), 5)).await.unwrap();
    }
    assert_eq!(
        voice.share(start(who(4), 5)).await,
        Err(ErrorCode::ShareLimitReached)
    );
    assert_eq!(
        voice.share(start(who(1), 5)).await,
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(
        voice.share(start(who(5), 5)).await,
        Err(ErrorCode::InvalidState),
        "pas dans ce canal"
    );
    let watch = |spectator, sharer| ShareOrder::Watch(who(spectator), user(sharer));
    assert_eq!(voice.share(watch(4, 1)).await, Ok(()));
    assert_eq!(voice.share(watch(5, 1)).await, Err(ErrorCode::InvalidState));
    assert_eq!(voice.share(watch(4, 4)).await, Err(ErrorCode::NotFound));
    let snapshot = voice.snapshot().await.unwrap();
    assert_eq!(snapshot.shares, [share(1, 5), share(2, 5), share(3, 5)]);
    let stop = ShareOrder::StopOne(user(4), ShareStopReason::Stopped);
    assert_eq!(voice.share(stop).await, Err(ErrorCode::NotFound));
    let stop = ShareOrder::Stop(vec![user(1), user(9)], ShareStopReason::NotAllowed);
    voice.share(stop).await.unwrap();
    voice.share(start(who(4), 5)).await.unwrap();
}

/// F110 : l'invitation est posée par le déplacement réussi, avant les
/// messages du canal réservé ; en le quittant, l'invité reçoit la
/// disposition sans ce canal.
#[tokio::test]
async fn guest_receives_its_reserved_channel_until_it_leaves() {
    let (voice, _task, mut inboxes) = setup(&[1]).await;
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    next_voice(&mut inboxes[0]).await;
    voice.moderate(move_to(7, true)).await.unwrap();
    let mut seen = Vec::new();
    while seen.len() < 3 {
        seen.push(next_voice(&mut inboxes[0]).await);
    }
    assert!(matches!(seen[0], ServerMessage::VoiceMoved { .. }));
    assert!(
        matches!(seen[2], ServerMessage::VoiceJoined { channel_id, .. } if channel_id == channel(7))
    );
    voice.moderate(Moderation::Remove(user(1))).await.unwrap();
    let left = ServerMessage::VoiceLeft {
        user_id: user(1),
        channel_id: channel(7),
        reason: VoiceLeaveReason::Removed,
    };
    assert_eq!(next_voice(&mut inboxes[0]).await, left);
    assert_eq!(layout_ids(next_voice(&mut inboxes[0]).await), [5, 6]);
}

/// F110 : un déplacement refusé (cible sortie du vocal entre-temps, ou
/// déjà dans ce canal) ne pose ni ne retire d'invitation.
#[tokio::test]
async fn a_refused_move_changes_no_invitation() {
    let (voice, _task, mut inboxes) = setup(&[1, 2]).await;
    let refused = voice.moderate(move_to(7, true)).await;
    assert_eq!(refused, Err(ErrorCode::InvalidState), "hors vocal");
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    voice.moderate(move_to(7, true)).await.unwrap();
    let again = voice.moderate(move_to(7, true)).await;
    assert_eq!(again, Err(ErrorCode::InvalidState), "déjà dans ce canal");
    // Toujours invité : il reçoit l'arrivée d'un autre dans le canal 7.
    voice
        .join(who(2), channel(7), SelfVoice::Open)
        .await
        .unwrap();
    let mut joined = false;
    while !joined {
        let message = next_voice(&mut inboxes[0]).await;
        assert!(
            !matches!(message, ServerMessage::LayoutChanged { .. }),
            "invitation retirée"
        );
        joined =
            matches!(message, ServerMessage::VoiceJoined { user_id, .. } if user_id == user(2));
    }
}

/// F110 : deux déplacements de suite du même membre, d'abord dans le canal
/// réservé puis ailleurs : il finit assis ailleurs, sans invitation.
#[tokio::test]
async fn successive_moves_leave_no_seated_guest_without_invitation() {
    let (voice, _task, mut inboxes) = setup(&[1]).await;
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    voice.moderate(move_to(7, true)).await.unwrap();
    voice.moderate(move_to(6, false)).await.unwrap();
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

fn move_to(channel_id: u64, guest: bool) -> Moderation {
    Moderation::Move {
        user: user(1),
        channel: channel(channel_id),
        guest,
    }
}

fn layout_ids(message: ServerMessage) -> Vec<u64> {
    let ServerMessage::LayoutChanged { channels, .. } = message else {
        panic!("disposition attendue : {message:?}");
    };
    channels.iter().map(|channel| channel.id.get()).collect()
}
