//! Priority speaker on a real server (F429, F440, F441): who may take it,
//! each of its ends, and who is told.

mod common;
mod voice_common;

use common::Client;
use disvoice_protocol::{
    ChannelAudience, ChannelId, ClientMessage, ErrorCode, PriorityEvent, PriorityRequest,
    PriorityState, Role, SelfVoice, ServerMessage, ServerMute, SpeakingState, UserId,
};
use voice_common::{Member, Speaker, VoiceServer, join, start_with_admin};

fn priority(state: PriorityState) -> ClientMessage {
    ClientMessage::Priority(PriorityRequest::SetPrioritySpeaker { state })
}

fn speaking(state: SpeakingState) -> ClientMessage {
    ClientMessage::SetSpeaking { state }
}

fn changed(user_id: UserId, channel_id: ChannelId, state: PriorityState) -> ServerMessage {
    ServerMessage::Priority(PriorityEvent::PrioritySpeakerChanged {
        user_id,
        channel_id,
        state,
    })
}

fn is_priority(message: &ServerMessage) -> bool {
    matches!(message, ServerMessage::Priority(_))
}

/// Next priority message received.
async fn next_priority(member: &mut Member) -> ServerMessage {
    member.expect(is_priority).await
}

/// Messages received by `member` until `last`, included.
async fn until(member: &mut Member, last: impl Fn(&ServerMessage) -> bool) -> Vec<ServerMessage> {
    let mut received = Vec::new();
    loop {
        let message = member.expect(|_| true).await;
        let done = last(&message);
        received.push(message);
        if done {
            return received;
        }
    }
}

/// `boss`, admin, in the lobby with `bob`, a member; `second`, another
/// admin, and `watcher`, a member, see the lobby from outside voice.
struct Scene {
    server: VoiceServer,
    boss: Member,
    second: Member,
    bob: Member,
    watcher: Member,
}

impl Scene {
    async fn open() -> Self {
        let client = Client::new();
        let server = start_with_admin(&client).await;
        let mut boss = Member::connect_as(&server, client, "chef").await;
        let second = Member::connect(&server, "adjoint").await;
        let promoted = boss.connection.set_role(second.user_id, Role::Admin).await;
        promoted.unwrap();
        let mut bob = Member::connect(&server, "bob").await;
        let watcher = Member::connect(&server, "temoin").await;
        bob.request(join(server.lobby)).await.unwrap();
        boss.request(join(server.lobby)).await.unwrap();
        Self {
            server,
            boss,
            second,
            bob,
            watcher,
        }
    }

    /// The boss takes the priority: bob learns it.
    async fn take(&mut self) {
        let taken = self.boss.request(priority(PriorityState::Priority)).await;
        assert_eq!(taken, Ok(()));
        self.bob_hears(PriorityState::Priority).await;
    }

    /// Next priority message of bob: the boss, in the lobby, in this state.
    async fn bob_hears(&mut self, state: PriorityState) {
        let expected = changed(self.boss.user_id, self.server.lobby, state);
        assert_eq!(next_priority(&mut self.bob).await, expected);
    }

    /// The boss takes the priority, then loses it by their own request.
    async fn ends_by_own(&mut self, request: ClientMessage) {
        self.take().await;
        self.boss.request(request).await.unwrap();
        self.bob_hears(PriorityState::Normal).await;
    }

    /// The boss takes the priority, then loses it by a request of the other
    /// admin.
    async fn ends_by_second(&mut self, request: ClientMessage) {
        self.take().await;
        self.second.request(request).await.unwrap();
        self.bob_hears(PriorityState::Normal).await;
    }
}

/// F429: a member is refused, in voice or not, for both states; nobody
/// learns anything. Promoted, the same member may.
#[tokio::test]
async fn members_are_refused_until_promoted() {
    let mut scene = Scene::open().await;
    let (bob_id, lobby) = (scene.bob.user_id, scene.server.lobby);
    for state in [PriorityState::Priority, PriorityState::Normal] {
        for member in [&mut scene.bob, &mut scene.watcher] {
            let refused = member.request(priority(state)).await;
            assert_eq!(refused, Err(ErrorCode::Forbidden));
        }
    }
    let promoted = scene.second.connection.set_role(bob_id, Role::Admin).await;
    promoted.unwrap();
    let taken = scene.bob.request(priority(PriorityState::Priority)).await;
    assert_eq!(taken, Ok(()));
    // The first priority message received: the refusals announced nothing.
    let first = next_priority(&mut scene.boss).await;
    assert_eq!(first, changed(bob_id, lobby, PriorityState::Priority));
}

/// F441: an admin outside voice, declared muted or deafened, or muted by an
/// admin is refused.
#[tokio::test]
async fn an_admin_outside_voice_or_muted_is_refused() {
    let mut scene = Scene::open().await;
    let refused = Err(ErrorCode::InvalidState);
    let take = || priority(PriorityState::Priority);
    assert_eq!(scene.second.request(take()).await, refused);
    for state in [SelfVoice::Muted, SelfVoice::Deafened] {
        let declare = ClientMessage::SetSelfVoice { state };
        scene.boss.request(declare).await.unwrap();
        assert_eq!(scene.boss.request(take()).await, refused, "{state:?}");
    }
    let open = ClientMessage::SetSelfVoice {
        state: SelfVoice::Open,
    };
    scene.boss.request(open).await.unwrap();
    let mute = |state| ClientMessage::ServerMute {
        user_id: scene.boss.user_id,
        state,
    };
    let (muted, unmuted) = (mute(ServerMute::Muted), mute(ServerMute::Unmuted));
    scene.second.request(muted).await.unwrap();
    assert_eq!(scene.boss.request(take()).await, refused);
    scene.second.request(unmuted).await.unwrap();
    // The first priority message bob receives is this one.
    scene.take().await;
}

/// F441: the ends of someone who stays in the channel: key released, mic or
/// headset off, muted by an admin, role lost.
#[tokio::test]
async fn the_priority_ends_when_released_muted_or_demoted() {
    let mut scene = Scene::open().await;
    let boss_id = scene.boss.user_id;
    scene.ends_by_own(priority(PriorityState::Normal)).await;
    for state in [SelfVoice::Muted, SelfVoice::Deafened] {
        scene
            .ends_by_own(ClientMessage::SetSelfVoice { state })
            .await;
        let open = ClientMessage::SetSelfVoice {
            state: SelfVoice::Open,
        };
        scene.boss.request(open).await.unwrap();
    }
    let mute = |state| ClientMessage::ServerMute {
        user_id: boss_id,
        state,
    };
    scene.ends_by_second(mute(ServerMute::Muted)).await;
    let unmuted = scene.second.request(mute(ServerMute::Unmuted)).await;
    unmuted.unwrap();
    // Still in the channel: the speaker is told too.
    let demote = ClientMessage::SetRole {
        user_id: boss_id,
        role: Role::Member,
    };
    scene.ends_by_second(demote).await;
    scene
        .boss
        .expect(|message| {
            matches!(message, ServerMessage::RoleChanged { user_id, .. } if *user_id == boss_id)
        })
        .await;
    let ended = changed(boss_id, scene.server.lobby, PriorityState::Normal);
    assert_eq!(next_priority(&mut scene.boss).await, ended);
    let refused = scene.boss.request(priority(PriorityState::Priority)).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
}

/// F441: the ends of someone who leaves the channel: by themselves, moved or
/// removed by an admin, disconnected.
#[tokio::test]
async fn the_priority_ends_when_leaving_moved_removed_or_disconnected() {
    let mut scene = Scene::open().await;
    let (lobby, other) = (scene.server.lobby, scene.server.other);
    let boss_id = scene.boss.user_id;
    scene.ends_by_own(ClientMessage::LeaveVoice).await;
    scene.boss.request(join(lobby)).await.unwrap();
    scene.ends_by_own(join(other)).await;
    scene.boss.request(join(lobby)).await.unwrap();
    let move_away = ClientMessage::MoveVoice {
        user_id: boss_id,
        channel_id: other,
    };
    scene.ends_by_second(move_away).await;
    scene.boss.request(join(lobby)).await.unwrap();
    let remove = ClientMessage::RemoveFromVoice { user_id: boss_id };
    scene.ends_by_second(remove).await;
    scene.boss.request(join(lobby)).await.unwrap();
    scene.take().await;
    let Scene {
        server,
        boss,
        mut bob,
        ..
    } = scene;
    boss.connection.close().await.unwrap();
    let ended = changed(boss_id, server.lobby, PriorityState::Normal);
    assert_eq!(next_priority(&mut bob).await, ended);
}

/// F441: a lost audio link ends the priority, though the admin stays in the
/// channel.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_priority_ends_with_the_audio_link() {
    let client = Client::new();
    let server = start_with_admin(&client).await;
    let lobby = server.lobby;
    let mut bob = Member::connect(&server, "bob").await;
    bob.request(join(lobby)).await.unwrap();
    let mut boss = Speaker::join_as(&server, client, "chef", lobby).await;
    boss.settle().await;
    let Speaker {
        member: mut boss,
        session,
        ..
    } = boss;
    let taken = boss.request(priority(PriorityState::Priority)).await;
    assert_eq!(taken, Ok(()));
    let started = changed(boss.user_id, lobby, PriorityState::Priority);
    assert_eq!(next_priority(&mut bob).await, started);

    session.close().await;
    let received = until(&mut bob, is_priority).await;
    let left = |message: &ServerMessage| matches!(message, ServerMessage::VoiceLeft { .. });
    assert!(!received.iter().any(left), "the admin stays in the channel");
    let ended = changed(boss.user_id, lobby, PriorityState::Normal);
    assert_eq!(received.last(), Some(&ended));
    let late = Member::connect(&server, "carole").await;
    let states = &late.connection.welcome().server.voice_states;
    assert!(states.iter().any(|state| state.user_id == boss.user_id));
}

/// F440: whoever sees the channel without being in it receives
/// `speaking_changed`, never `priority_speaker_changed`, admins included.
#[tokio::test]
async fn those_who_only_see_the_channel_are_never_told() {
    let mut scene = Scene::open().await;
    scene
        .boss
        .request(speaking(SpeakingState::Speaking))
        .await
        .unwrap();
    scene.ends_by_own(priority(PriorityState::Normal)).await;
    scene
        .boss
        .request(speaking(SpeakingState::Silent))
        .await
        .unwrap();
    let silent = |message: &ServerMessage| {
        matches!(
            message,
            ServerMessage::SpeakingChanged {
                state: SpeakingState::Silent,
                ..
            }
        )
    };
    for outside in [&mut scene.watcher, &mut scene.second] {
        let received = until(outside, silent).await;
        let spoke = received.iter().any(|message| {
            matches!(message, ServerMessage::SpeakingChanged { user_id, state: SpeakingState::Speaking, .. }
                if *user_id == scene.boss.user_id)
        });
        assert!(spoke, "{received:?}");
        assert!(!received.iter().any(is_priority), "{received:?}");
    }
}

/// F440, F441: an arrival learns the ongoing priority after its own
/// `voice_joined`, a guest of a reserved channel too.
#[tokio::test]
async fn an_arrival_and_a_guest_learn_the_ongoing_priority() {
    let mut scene = Scene::open().await;
    let (lobby, reserved) = (scene.server.lobby, scene.server.other);
    let boss_id = scene.boss.user_id;
    scene.take().await;
    let watcher_id = scene.watcher.user_id;
    scene.watcher.connection.send(join(lobby)).await.unwrap();
    let received = until(&mut scene.watcher, is_priority).await;
    let joined = received.iter().any(|message| {
        matches!(message, ServerMessage::VoiceJoined { user_id, .. } if *user_id == watcher_id)
    });
    assert!(joined, "{received:?}");
    let ongoing = changed(boss_id, lobby, PriorityState::Priority);
    assert_eq!(received.last(), Some(&ongoing));

    let admins = ChannelAudience::Admins;
    let changed_audience = scene
        .second
        .connection
        .set_channel_audience(reserved, admins);
    changed_audience.await.unwrap();
    scene.boss.request(join(reserved)).await.unwrap();
    scene.bob_hears(PriorityState::Normal).await;
    let taken = scene.boss.request(priority(PriorityState::Priority)).await;
    assert_eq!(taken, Ok(()));
    let invite = ClientMessage::MoveVoice {
        user_id: scene.bob.user_id,
        channel_id: reserved,
    };
    scene.second.request(invite).await.unwrap();
    let ongoing = changed(boss_id, reserved, PriorityState::Priority);
    assert_eq!(next_priority(&mut scene.bob).await, ongoing);
}

/// F441: a moved admin is not a priority speaker where they arrive; there,
/// a new request starts one.
#[tokio::test]
async fn a_moved_admin_arrives_without_priority() {
    let mut scene = Scene::open().await;
    let (boss_id, other) = (scene.boss.user_id, scene.server.other);
    let mut carol = Member::connect(&scene.server, "carole").await;
    carol.request(join(other)).await.unwrap();
    let move_away = ClientMessage::MoveVoice {
        user_id: boss_id,
        channel_id: other,
    };
    scene.ends_by_second(move_away).await;
    scene
        .boss
        .request(speaking(SpeakingState::Speaking))
        .await
        .unwrap();
    let spoke = |message: &ServerMessage| matches!(message, ServerMessage::SpeakingChanged { .. });
    let received = until(&mut carol, spoke).await;
    assert!(!received.iter().any(is_priority), "{received:?}");
    let taken = scene.boss.request(priority(PriorityState::Priority)).await;
    assert_eq!(taken, Ok(()));
    let started = changed(boss_id, other, PriorityState::Priority);
    assert_eq!(next_priority(&mut carol).await, started);
}

/// F441: asking again for the current state is accepted and not broadcast.
#[tokio::test]
async fn a_request_that_changes_nothing_is_not_broadcast() {
    let mut scene = Scene::open().await;
    scene.take().await;
    for state in [
        PriorityState::Priority,
        PriorityState::Priority,
        PriorityState::Normal,
        PriorityState::Normal,
    ] {
        assert_eq!(scene.boss.request(priority(state)).await, Ok(()));
    }
    scene
        .boss
        .request(speaking(SpeakingState::Silent))
        .await
        .unwrap();
    let silent = |message: &ServerMessage| matches!(message, ServerMessage::SpeakingChanged { .. });
    let received = until(&mut scene.bob, silent).await;
    let priorities: Vec<_> = received.into_iter().filter(is_priority).collect();
    let ended = changed(
        scene.boss.user_id,
        scene.server.lobby,
        PriorityState::Normal,
    );
    assert_eq!(priorities, [ended]);
}
