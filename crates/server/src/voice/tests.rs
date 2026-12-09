//! Tâche du vocal pilotée par ses messages, sans client WebRTC : présence,
//! diffusion et refus hors du vocal. Modération et partages : `tests/`.

mod moderation;

use disvoice_protocol::{
    ChannelAudience, ChannelInfo, ChannelKind, ChannelName, HistoryMode, Nickname, OnlineUser,
    Position, Role, ServerMessage, ServerMute,
};

use disvoice_protocol::{
    ChannelId, SelfVoice, SessionDescription, SpeakingState, VoiceLeaveReason, VoiceState,
};

use super::*;
use crate::hub::OnlineSession;
use crate::rights::HistoryFloor;
use crate::server_info::Layout;

fn who(id: u64) -> Participant {
    Participant {
        user: user(id),
        serial: id,
    }
}
use crate::hub::{self, Outbox};

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn seat(id: u64, channel_id: u64) -> VoiceState {
    VoiceState {
        user_id: user(id),
        channel_id: channel(channel_id),
        server_mute: ServerMute::Unmuted,
        self_voice: SelfVoice::Open,
    }
}

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

/// Canaux vocaux publics 5 et 6, et canal 7 réservé aux admins.
fn layout() -> Layout {
    let voice = |id, audience| ChannelInfo {
        id: channel(id),
        category_id: None,
        name: ChannelName::new(format!("c{id}")).unwrap(),
        kind: ChannelKind::Voice {
            bitrate: disvoice_protocol::Bitrate::DEFAULT,
            share: disvoice_protocol::SharePolicy::Everyone,
        },
        position: Position(0),
        history: HistoryMode::SinceJoin,
        audience,
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
    };
    Layout {
        categories: Vec::new(),
        channels: vec![
            voice(5, ChannelAudience::Everyone),
            voice(6, ChannelAudience::Everyone),
            voice(7, ChannelAudience::Admins),
        ],
    }
}

/// Registre, tâche du vocal et une session de membre inscrite par
/// utilisateur. La tâche du vocal vit tant que son `VoiceTask` est gardé.
async fn setup(users: &[u64]) -> (VoiceHandle, VoiceTask, Vec<mpsc::Receiver<ServerMessage>>) {
    let (voice, task, inboxes, _hub) = setup_with_hub(users).await;
    (voice, task, inboxes)
}

/// Comme `setup`, avec le registre.
async fn setup_with_hub(
    users: &[u64],
) -> (
    VoiceHandle,
    VoiceTask,
    Vec<mpsc::Receiver<ServerMessage>>,
    hub::HubHandle,
) {
    let hub = hub::spawn(&layout());
    let mut inboxes = Vec::new();
    for id in users {
        let (outbox, inbox): (Outbox, _) = mpsc::channel(64);
        let online = OnlineUser {
            user_id: user(*id),
            nickname: Nickname::new(format!("user{id}")).unwrap(),
            role: Role::Member,
        };
        let session = OnlineSession::new(online, HistoryFloor::default());
        hub.join(session, outbox, crate::config::MaxUsers::DEFAULT)
            .await
            .unwrap()
            .unwrap();
        inboxes.push(inbox);
    }
    let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let (voice, task) = spawn(
        socket,
        crate::announce::fixed(None),
        hub.clone(),
        HashSet::new(),
        VideoBitrate::DEFAULT,
    )
    .unwrap();
    (voice, task, inboxes, hub)
}

/// Prochain message vocal reçu (les arrivées d'utilisateurs sont ignorées).
async fn next_voice(inbox: &mut mpsc::Receiver<ServerMessage>) -> ServerMessage {
    loop {
        match inbox.recv().await.unwrap() {
            ServerMessage::UserConnected { .. } => continue,
            message => return message,
        }
    }
}

#[tokio::test]
async fn presence_is_broadcast_and_listed() {
    let (voice, _task, mut inboxes) = setup(&[1, 2]).await;
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    let joined = ServerMessage::VoiceJoined {
        user_id: user(1),
        channel_id: channel(5),
        server_mute: ServerMute::Unmuted,
        self_voice: SelfVoice::Open,
        reason: disvoice_protocol::VoiceJoinReason::Joined,
    };
    assert_eq!(next_voice(&mut inboxes[1]).await, joined);
    let states = voice.states().await.unwrap();
    assert_eq!(states, vec![seat(1, 5)]);
    // Fin d'une ancienne session : ignorée ; fin de la bonne : départ.
    voice
        .disconnect(
            Participant {
                user: user(1),
                serial: 99,
            },
            VoiceLeaveReason::Disconnected,
        )
        .await
        .unwrap();
    assert_eq!(voice.states().await.unwrap().len(), 1);
    voice
        .disconnect(who(1), VoiceLeaveReason::Disconnected)
        .await
        .unwrap();
    let left = ServerMessage::VoiceLeft {
        user_id: user(1),
        channel_id: channel(5),
        reason: VoiceLeaveReason::Disconnected,
    };
    assert_eq!(next_voice(&mut inboxes[1]).await, left);
}

#[tokio::test]
async fn evicted_seats_leave_and_others_stay() {
    let (voice, _task, mut inboxes) = setup(&[1, 2, 3]).await;
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    voice
        .join(who(2), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    voice
        .join(who(3), channel(6), SelfVoice::Open)
        .await
        .unwrap();
    // La place de 3 a changé entre-temps : ignorée.
    let eviction = |id, channel_id, reason| Eviction {
        user: user(id),
        channel: channel(channel_id),
        reason,
    };
    let evictions = vec![
        eviction(1, 5, VoiceLeaveReason::Deleted),
        eviction(2, 5, VoiceLeaveReason::Restricted),
        eviction(3, 5, VoiceLeaveReason::Deleted),
    ];
    voice.evict(evictions).await.unwrap();
    let states = voice.states().await.unwrap();
    assert_eq!(states, vec![seat(3, 6)]);
    // Chaque départ porte la raison de sa place (F136).
    let mut left = Vec::new();
    while left.len() < 2 {
        if let ServerMessage::VoiceLeft {
            user_id, reason, ..
        } = next_voice(&mut inboxes[2]).await
        {
            left.push((user_id, reason));
        }
    }
    left.sort_by_key(|(user_id, _)| *user_id);
    assert_eq!(
        left,
        vec![
            (user(1), VoiceLeaveReason::Deleted),
            (user(2), VoiceLeaveReason::Restricted)
        ]
    );
}

/// Un membre ne reçoit ni présence ni « qui parle » d'un canal réservé.
#[tokio::test]
async fn reserved_channel_events_do_not_reach_members() {
    let (voice, _task, mut inboxes) = setup(&[1, 2]).await;
    voice
        .join(who(1), channel(7), SelfVoice::Open)
        .await
        .unwrap();
    voice
        .speaking(who(1), SpeakingState::Speaking)
        .await
        .unwrap();
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    let joined = ServerMessage::VoiceJoined {
        user_id: user(1),
        channel_id: channel(5),
        server_mute: ServerMute::Unmuted,
        self_voice: SelfVoice::Open,
        reason: disvoice_protocol::VoiceJoinReason::Joined,
    };
    // Rien du canal 7 : le premier message vocal reçu est l'arrivée dans 5.
    assert_eq!(next_voice(&mut inboxes[1]).await, joined);
}

#[tokio::test]
async fn requests_outside_voice_are_invalid() {
    let (voice, _task, _inboxes) = setup(&[1]).await;
    let sdp = SessionDescription::new("v=0").unwrap();
    let local = "127.0.0.1".parse().unwrap();
    let refused = Err(ErrorCode::InvalidState);
    assert_eq!(voice.offer(who(1), local, sdp.clone()).await, refused);
    assert_eq!(voice.answer(who(1), sdp).await, refused);
    assert_eq!(
        voice.speaking(who(1), SpeakingState::Speaking).await,
        refused
    );
    // Quitter sans être dans un canal est sans effet.
    assert_eq!(voice.leave(user(1), VoiceLeaveReason::Left).await, Ok(()));
}

#[tokio::test]
async fn invalid_offer_is_refused_without_opening_a_session() {
    let (voice, _task, _inboxes) = setup(&[1]).await;
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    let local = "127.0.0.1".parse().unwrap();
    let garbage = SessionDescription::new("m=audio n'importe quoi").unwrap();
    assert_eq!(
        voice.offer(who(1), local, garbage).await,
        Err(ErrorCode::MalformedMessage)
    );
    // Pas de session ouverte : une réponse reste hors d'état.
    let answer = SessionDescription::new("v=0").unwrap();
    assert_eq!(
        voice.answer(who(1), answer).await,
        Err(ErrorCode::InvalidState)
    );
}

#[tokio::test]
async fn only_the_joining_session_can_negotiate() {
    let (voice, _task, _inboxes) = setup(&[1]).await;
    voice
        .join(who(1), channel(5), SelfVoice::Open)
        .await
        .unwrap();
    let other_session = Participant {
        user: user(1),
        serial: 2,
    };
    let local = "127.0.0.1".parse().unwrap();
    let sdp = SessionDescription::new("v=0").unwrap();
    assert_eq!(
        voice.offer(other_session, local, sdp).await,
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(
        voice.speaking(other_session, SpeakingState::Speaking).await,
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(
        voice.speaking(who(1), SpeakingState::Speaking).await,
        Ok(())
    );
}
