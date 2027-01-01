//! « Parler » with real frames (F605, F607, F110): a voice is relayed only with
//! the right, found again with it, and apart from the cut of a moderator. What
//! is not heard is measured against an admin who speaks at the same time, and
//! whom everyone hears.

mod common;
mod voice_common;

use common::Client;
use common::settings::{Whom, allow};
use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelAction, ChannelId, ClientMessage, ErrorCode, ServerMessage, ServerMute, SpeakingState,
    SpeechRight, UserId,
};
use voice_common::{ENOUGH, Member, RUN_TIMEOUT, Speaker, VoiceServer, start_with_admin};

/// Alice, a member, then two admins: bob, who listens, and the boss; all three
/// send frames in the lobby. The admin who gives the rights is outside voice.
struct Scene {
    server: VoiceServer,
    admin: Member,
    alice: Speaker,
    bob: Speaker,
    boss: Speaker,
}

impl Scene {
    /// Everyone speaks in the lobby if `whom` is everyone.
    async fn open(whom: Whom) -> Self {
        let client = Client::new();
        let server = start_with_admin(&client).await;
        let mut admin = Member::connect_as(&server, client, "chef").await;
        speak_for(&mut admin, server.lobby, whom).await;
        let mut alice = Speaker::join(&server, "alice", server.lobby).await;
        alice.settle().await;
        let (mut bob, mut boss) = (Client::new(), Client::new());
        for (client, name) in [(&mut bob, "bob"), (&mut boss, "boss")] {
            let chief = Member::connect_as(&server, client.twin(), name).await;
            let promoted = admin.connection.set_role(chief.user_id, Role::Admin).await;
            promoted.unwrap();
        }
        let bob = Speaker::join_as(&server, bob, "bob", server.lobby).await;
        let boss = Speaker::join_as(&server, boss, "boss", server.lobby).await;
        Self {
            server,
            admin,
            alice,
            bob,
            boss,
        }
    }

    fn alice_id(&self) -> UserId {
        self.alice.member.user_id
    }

    /// Frames of alice that bob hears while he hears [`ENOUGH`] of the boss's,
    /// those already on their way left out.
    async fn heard(&mut self) -> usize {
        let (alice, boss) = (self.alice_id(), self.boss.member.user_id);
        for _ in 0..2 {
            self.bob.received.clear();
            let of_boss = |bob: &Speaker| bob.received.get(&boss).copied().unwrap_or(0);
            let done = std::sync::atomic::AtomicBool::new(false);
            let over = || done.load(std::sync::atomic::Ordering::SeqCst);
            tokio::join!(
                self.bob.run_until(RUN_TIMEOUT, |bob| {
                    let enough = of_boss(bob) >= ENOUGH;
                    done.store(enough, std::sync::atomic::Ordering::SeqCst);
                    enough
                }),
                self.alice.run_until(RUN_TIMEOUT, |_| over()),
                self.boss.run_until(RUN_TIMEOUT, |_| over()),
            );
            assert!(over(), "bob does not hear the boss");
        }
        self.bob.received.get(&alice).copied().unwrap_or(0)
    }

    async fn speak_for(&mut self, channel: ChannelId, whom: Whom) {
        speak_for(&mut self.admin, channel, whom).await;
    }

    async fn mute(&mut self, state: ServerMute) {
        let user_id = self.alice_id();
        let order = ClientMessage::ServerMute { user_id, state };
        self.admin.request(order).await.unwrap();
    }

    async fn move_alice(&mut self, channel_id: ChannelId) {
        let user_id = self.alice_id();
        let order = ClientMessage::MoveVoice {
            user_id,
            channel_id,
        };
        self.admin.request(order).await.unwrap();
        let moved = ServerMessage::VoiceMoved { channel_id };
        self.alice.member.expect(|message| *message == moved).await;
        self.alice.reopen().await;
    }

    async fn says(&mut self) -> Result<(), ErrorCode> {
        let state = SpeakingState::Speaking;
        let request = ClientMessage::SetSpeaking { state };
        self.alice.member.request(request).await
    }
}

/// Answered, the admin knows that the voice follows.
async fn speak_for(admin: &mut Member, channel: ChannelId, whom: Whom) {
    let list = allow(ChannelAction::Speak, whom);
    let set = admin.connection.set_channel_setting(channel, list).await;
    set.unwrap();
}

/// F605, F607, F108: no frame without the right, whether it was lost or never
/// had; then again once it is back. Unmuted by a moderator, one without the
/// right is not heard, nor one with the right who is still muted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_voice_is_relayed_only_with_the_right() {
    let mut scene = Scene::open(Whom::Admins).await;
    let lobby = scene.server.lobby;
    assert_eq!(scene.heard().await, 0, "entered without the right");
    assert_eq!(scene.says().await, Err(ErrorCode::Forbidden));
    let arrived = &scene.bob.member.connection.welcome().server.voice_states;
    let alice = arrived.iter().find(|s| s.user_id == scene.alice_id());
    assert_eq!(alice.unwrap().speech, SpeechRight::ListenOnly);

    scene.speak_for(lobby, Whom::Everyone).await;
    assert!(scene.heard().await > 0, "given the right");

    scene.speak_for(lobby, Whom::Admins).await;
    assert_eq!(scene.heard().await, 0, "lost it");
    scene.mute(ServerMute::Muted).await;
    scene.mute(ServerMute::Unmuted).await;
    assert_eq!(scene.heard().await, 0, "unmuted without the right");

    scene.mute(ServerMute::Muted).await;
    scene.speak_for(lobby, Whom::Everyone).await;
    assert_eq!(scene.heard().await, 0, "the right, but still muted");
    scene.mute(ServerMute::Unmuted).await;
    assert!(scene.heard().await > 0, "both again");
}

/// F110, D80: moved where they see nothing and may not speak, they are heard
/// for the passage; back where they may not speak either, they are not.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_guest_is_heard_for_the_passage_only() {
    let mut scene = Scene::open(Whom::Admins).await;
    let (lobby, reserved) = (scene.server.lobby, scene.server.other);
    scene.speak_for(reserved, Whom::Admins).await;
    let hidden = allow(ChannelAction::View, Whom::Admins);
    let set = scene.admin.connection.set_channel_setting(reserved, hidden);
    set.await.unwrap();
    assert_eq!(scene.heard().await, 0, "before");
    for speaker in [&mut scene.bob, &mut scene.boss] {
        speaker.rejoin(reserved).await;
    }
    scene.move_alice(reserved).await;
    assert!(scene.heard().await > 0, "during");
    for speaker in [&mut scene.bob, &mut scene.boss] {
        speaker.rejoin(lobby).await;
    }
    scene.move_alice(lobby).await;
    assert_eq!(scene.heard().await, 0, "after");
}
