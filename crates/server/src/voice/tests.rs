//! Voice task driven by its messages, without WebRTC client: presence,
//! broadcast and refusal outside voice. Moderation, videos and
//! versions wanted: `tests/`.

mod moderation;
mod priority;
mod rights;
mod speaking;
mod versions;
mod videos;

use crate::rights::fixtures::{Rank, standing_of};
use disvoice_protocol::{
    ChannelAudience, ChannelInfo, ChannelKind, ChannelName, HistoryMode, Nickname, OnlineUser,
    Position, ServerMessage, ServerMute,
};

use disvoice_protocol::{
    ChannelId, SelfVoice, SessionDescription, SpeakingState, VoiceLeaveReason, VoiceState,
};

use super::*;
use crate::hub::OnlineSession;
use crate::rights::{HistoryFloor, table_of};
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

/// Public voice channels 5 and 6, and channel 7 reserved to admins.
fn layout() -> Layout {
    let voice = |id, audience| ChannelInfo {
        id: channel(id),
        category_id: None,
        name: ChannelName::new(format!("c{id}")).unwrap(),
        kind: ChannelKind::Voice {
            playback: disvoice_protocol::PlaybackPolicy::default(),
            bitrate: disvoice_protocol::Bitrate::DEFAULT,
            share: disvoice_protocol::SharePolicy::Everyone,
            webcam: disvoice_protocol::SharePolicy::Everyone,
        },
        position: Position(0),
        history: HistoryMode::SinceJoin,
        audience,
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
        files: disvoice_protocol::FilePolicy::default(),
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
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

impl VoiceHandle {
    /// Current presences.
    async fn states(&self) -> Result<Vec<VoiceState>, handle::VoiceClosed> {
        Ok(self.snapshot().await?.states)
    }
}

/// Users 1 to 9: these are members, the others admins.
fn roles(members: &[u64]) -> Vec<(u64, Rank)> {
    let role = |id| match members.contains(&id) {
        true => Rank::Member,
        false => Rank::Admin,
    };
    (1..=9).map(|id| (id, role(id))).collect()
}

/// An admin seated nowhere, who moves and removes the others.
const ADMIN: u64 = 9;

/// Registry, voice task and one registered session per user. For the
/// registry they are all members; for the voice task all admins, who may do
/// anything there, until a test hands it another table. The voice task lives
/// as long as its `VoiceTask` is kept.
async fn setup(users: &[u64]) -> (VoiceHandle, VoiceTask, Vec<mpsc::Receiver<ServerMessage>>) {
    let (voice, task, inboxes, _hub) = setup_with_hub(users).await;
    (voice, task, inboxes)
}

/// Like `setup`, with the registry.
async fn setup_with_hub(
    users: &[u64],
) -> (
    VoiceHandle,
    VoiceTask,
    Vec<mpsc::Receiver<ServerMessage>>,
    hub::HubHandle,
) {
    let hub = hub::spawn(std::sync::Arc::new(crate::SystemClock)).0;
    let members = roles(&[1, 2, 3, 4, 5, 6, 7, 8, 9]);
    hub.follow(table_of(1, &members, layout())).await;
    let mut inboxes = Vec::new();
    for id in users {
        let (outbox, inbox): (Outbox, _) = mpsc::channel(64);
        let online = OnlineUser {
            user_id: user(*id),
            nickname: Nickname::new(format!("user{id}")).unwrap(),
            standing: standing_of(Rank::Member),
            status: disvoice_protocol::Status::Online,
            avatar: None,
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
        (hub.clone(), crate::playback::PlaybackHandle::channel().0),
        MusicSetup {
            // No program.
            inbox: mpsc::unbounded_channel().1,
            timer: Arc::new(crate::clock::SystemTimer::default()),
        },
        HashSet::new(),
        VideoLimits::default(),
    )
    .unwrap();
    voice.follow(table_of(1, &roles(&[]), layout())).await;
    (voice, task, inboxes, hub)
}

/// Everything `inbox` received up to now: the registry answered a request
/// made after the last announcement.
async fn received(
    hub: &hub::HubHandle,
    inbox: &mut mpsc::Receiver<ServerMessage>,
) -> Vec<ServerMessage> {
    hub.sessions().await.unwrap();
    std::iter::from_fn(|| inbox.try_recv().ok()).collect()
}

/// `id` joins this channel, microphone and headset open.
async fn join(voice: &VoiceHandle, id: u64, channel_id: u64) {
    voice
        .join(who(id), channel(channel_id), SelfVoice::Open)
        .await
        .unwrap();
}

/// Next voice message received (user arrivals are ignored).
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
    // End of an old session: ignored; end of the right one: departure.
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
async fn lost_seats_are_left_and_others_stay() {
    let (voice, _task, mut inboxes) = setup(&[1, 2, 3, 4]).await;
    for (id, channel_id) in [(1, 5), (2, 5), (3, 6), (4, 7)] {
        join(&voice, id, channel_id).await;
    }
    // Channel 5 is gone, and 4 no longer sees channel 7.
    let mut after = layout();
    after.channels.remove(0);
    let stale = table_of(1, &roles(&[1, 2, 3, 4]), Layout::default());
    voice.follow(table_of(2, &roles(&[4]), after)).await;
    voice.follow(stale).await;
    let states = voice.states().await.unwrap();
    assert_eq!(states, vec![seat(3, 6)]);
    // Each departure carries the reason of its seat (F136).
    let mut left = Vec::new();
    while left.len() < 2 {
        if let ServerMessage::VoiceLeft {
            user_id, reason, ..
        } = next_voice(&mut inboxes[2]).await
        {
            left.push((user_id, reason));
        }
    }
    // For the registry, 3 does not see channel 7: only 4 hears of theirs.
    loop {
        if let ServerMessage::VoiceLeft {
            user_id,
            channel_id,
            reason,
        } = next_voice(&mut inboxes[3]).await
            && channel_id == channel(7)
        {
            left.push((user_id, reason));
            break;
        }
    }
    left.sort_by_key(|(user_id, _)| *user_id);
    assert_eq!(
        left,
        vec![
            (user(1), VoiceLeaveReason::Deleted),
            (user(2), VoiceLeaveReason::Deleted),
            (user(4), VoiceLeaveReason::Restricted)
        ]
    );
}

/// A member receives neither presence nor "who speaks" of a reserved channel.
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
    // Nothing from channel 7: the first voice message received is the arrival in 5.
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
    // Leaving without being in a channel has no effect.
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
    // No open session: an answer stays out of state.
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
