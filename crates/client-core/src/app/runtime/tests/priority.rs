//! Priority speaker key end to end (F430, F431, F441, F447), against a real
//! server: Alice's complete engine with the test key listener; Bob, admin
//! too, connected directly, reads what the server sends to the channel.

use std::time::{Duration, Instant};

use crate::state::Role;
use disvoice_protocol::{
    ChannelId, ChannelName, ChannelType, ClientMessage, PriorityEvent, PriorityRequest,
    PriorityState, SelfVoice, ServerMessage, UserId,
};
use disvoice_server::RunningServer;

use super::closed_mic_busy::{hold_the_opening, open_at_last};
use super::profile::reader;
use super::voice::{Sound, join_salon};
use super::{Client, WAIT, channel, server, server_on};
use crate::app::audio_prefs::AudioPrefs;
use crate::audio::{Activation, DeviceChoice, FakeInput, InputBinding, InputEvent, MouseButton};
use crate::connection::Connection;
use crate::input::ShortcutLine;

const KEY: InputBinding = InputBinding::Mouse(MouseButton::Forward);

/// Under the voice detection threshold.
const FAINT: Option<f32> = Some(0.001);
const LOUD: Option<f32> = Some(0.3);

struct Stage {
    alice: Client,
    alice_id: UserId,
    sound: Sound,
    voice: Option<f32>,
    fake: FakeInput,
    bob: Connection,
    salon: ChannelId,
    _bob_dir: tempfile::TempDir,
}

impl Stage {
    /// Alice, admin, and Bob in "salon"; the key is followed.
    async fn set(server: &RunningServer, activation: Activation, voice: Option<f32>) -> Self {
        let fake = FakeInput::default();
        let mut prefs = AudioPrefs::default();
        prefs.audio.activation = activation;
        prefs.priority_speaker = Some(KEY);
        let mut alice = Client::launch_with(prefs, Some(Box::new(fake.clone()))).await;
        alice.add_server(server, "alice").await;
        Self::joined(server, alice, fake, voice).await
    }

    /// Alice, already added to the server, not in voice.
    async fn joined(
        server: &RunningServer,
        mut alice: Client,
        fake: FakeInput,
        voice: Option<f32>,
    ) -> Self {
        let token = server.admin_token().expect("first-start token");
        join_salon(&mut alice).await;
        let sound = Sound::open(&alice).await;
        let salon = channel(&alice.views.borrow(), "salon").expect("salon").id;
        let (mut bob, bob_dir) = reader(server).await;
        let alice_id = bob
            .welcome()
            .server
            .users
            .iter()
            .find(|user| user.nickname.as_str() == "alice")
            .expect("Alice online")
            .user_id;
        bob.redeem_admin_token(token).await.expect("Bob admin");
        let mut stage = Self {
            alice,
            alice_id,
            sound,
            voice,
            fake,
            bob,
            salon,
            _bob_dir: bob_dir,
        };
        stage.bob_joins(salon).await;
        stage.set_role(Role::Admin).await;
        stage.key_followed().await;
        stage
    }

    async fn send(&mut self, message: ClientMessage) {
        self.bob.send(message).await.expect("sent by Bob");
    }

    /// Alice's microphone captures until Bob receives what `wanted` keeps.
    async fn receive<T>(&mut self, wanted: impl Fn(ServerMessage) -> Option<T>) -> T {
        let deadline = Instant::now() + WAIT;
        let mut pace = tokio::time::interval(Duration::from_millis(5));
        loop {
            assert!(Instant::now() < deadline, "message never received by Bob");
            tokio::select! {
                message = self.bob.next_message() => {
                    if let Some(found) = wanted(message.expect("message")) {
                        return found;
                    }
                }
                _ = pace.tick() => self.sound.tick(self.voice, &mut Vec::new()),
            }
        }
    }

    /// Next change of priority told to Bob, about Alice, in `place`.
    async fn next_priority(&mut self, place: ChannelId) -> PriorityState {
        let alice = self.alice_id;
        self.receive(|message| match message {
            ServerMessage::Priority(PriorityEvent::PrioritySpeakerChanged {
                user_id,
                channel_id,
                state,
            }) => {
                assert_eq!((user_id, channel_id), (alice, place));
                Some(state)
            }
            _ => None,
        })
        .await
    }

    async fn bob_joins(&mut self, channel_id: ChannelId) {
        let me = self.bob.welcome().user_id;
        let self_voice = SelfVoice::Open;
        self.send(ClientMessage::JoinVoice {
            channel_id,
            self_voice,
        })
        .await;
        self.receive(|message| match message {
            ServerMessage::VoiceJoined { user_id, .. } if user_id == me => Some(()),
            _ => None,
        })
        .await;
    }

    async fn set_role(&mut self, role: Role) {
        let user_id = self.alice_id;
        self.send(crate::state::role::fixtures::set_role(user_id, role))
            .await;
        self.receive(|message| {
            (message == crate::state::role::fixtures::role_of(user_id, role)).then_some(())
        })
        .await;
    }

    /// The listener follows the key, and Alice's chain knows her role.
    async fn key_followed(&mut self) {
        self.speak(300).await;
        let list = self.fake.watching().expect("keys followed");
        assert_eq!(list.priority_speaker, Some(KEY));
    }

    fn key(&self, event: InputEvent) {
        self.fake.send_line(ShortcutLine::PrioritySpeaker, event);
    }

    /// Alice's microphone captures for `ms`; returns the frames that left her
    /// machine meanwhile.
    async fn speak(&mut self, ms: u64) -> u64 {
        let before = self.alice.app.sent().voice_frames();
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.sound.tick(self.voice, &mut Vec::new());
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        self.alice.app.sent().voice_frames() - before
    }

    /// Priorities Alice has asked for since the last call.
    fn asked(&self) -> Vec<PriorityState> {
        let sent = self.alice.app.sent().take_messages();
        sent.into_iter()
            .filter_map(|message| match message {
                ClientMessage::Priority(PriorityRequest::SetPrioritySpeaker { state }) => {
                    Some(state)
                }
                _ => None,
            })
            .collect()
    }

    async fn end(self) {
        self.alice.shutdown().await;
        let _ = self.bob.close().await;
    }
}

/// F430: in voice activation, under the threshold, Alice is heard only while
/// she holds the key, and Bob receives the start and the end.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_channel_receives_the_start_and_the_end_of_the_priority() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut stage = Stage::set(&server, Activation::Voice, FAINT).await;
    let salon = stage.salon;
    assert_eq!(stage.speak(500).await, 0, "witness, under the threshold");

    stage.key(InputEvent::Pressed);
    assert_eq!(stage.next_priority(salon).await, PriorityState::Priority);
    assert!(stage.speak(500).await >= 10, "microphone opened by the key");
    stage.key(InputEvent::Released);
    assert_eq!(stage.next_priority(salon).await, PriorityState::Normal);
    stage.speak(200).await;
    assert_eq!(stage.speak(500).await, 0, "microphone closed");
    let expected = [PriorityState::Priority, PriorityState::Normal];
    assert_eq!(stage.asked(), expected);
    stage.end().await;
    server.shutdown().await;
}

/// F441: moved with the key held, Alice keeps her microphone open without
/// asking for the priority again; she has it back by pressing again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn after_a_move_the_key_must_be_pressed_again() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut stage = Stage::set(&server, Activation::PushToTalk, LOUD).await;
    let salon = stage.salon;
    stage
        .send(ClientMessage::CreateChannel {
            category_id: None,
            name: ChannelName::new("autre").expect("name"),
            channel_type: ChannelType::Voice,
        })
        .await;
    let other = stage
        .receive(|message| match message {
            ServerMessage::LayoutChanged { channels, .. } => channels
                .iter()
                .find(|channel| channel.name.as_str() == "autre")
                .map(|channel| channel.id),
            _ => None,
        })
        .await;
    stage.key(InputEvent::Pressed);
    assert_eq!(stage.next_priority(salon).await, PriorityState::Priority);
    assert_eq!(stage.asked(), [PriorityState::Priority]);

    let user_id = stage.alice_id;
    let channel_id = other;
    stage
        .send(ClientMessage::MoveVoice {
            user_id,
            channel_id,
        })
        .await;
    assert_eq!(stage.next_priority(salon).await, PriorityState::Normal);
    stage.bob_joins(other).await;
    stage.speak(1_500).await;
    assert!(stage.speak(500).await >= 10, "microphone still open");
    assert_eq!(stage.asked(), [], "asked again without a press");

    stage.key(InputEvent::Released);
    stage.speak(500).await;
    stage.key(InputEvent::Pressed);
    assert_eq!(stage.next_priority(other).await, PriorityState::Priority);
    stage.end().await;
    server.shutdown().await;
}

/// F431, F447: admin role lost with the key held, or never had: in
/// push-to-talk, no frame leaves and nothing is asked for, but perhaps the end
/// of the priority as the role is lost, however loud the voice. Witness: admin again, the key opens the microphone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_key_of_a_member_sends_neither_a_frame_nor_a_request() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut stage = Stage::set(&server, Activation::PushToTalk, LOUD).await;
    let salon = stage.salon;
    stage.key(InputEvent::Pressed);
    assert_eq!(stage.next_priority(salon).await, PriorityState::Priority);
    stage.asked();

    stage.set_role(Role::Member).await;
    stage.speak(400).await;
    assert_eq!(stage.speak(1_000).await, 0, "key still held");
    // The microphone may close before the model learns the role (F447): it then
    // ends the priority it asked for, which the server has already done.
    let ended = stage.asked();
    let at_most_the_end = matches!(ended.as_slice(), [] | [PriorityState::Normal]);
    assert!(at_most_the_end, "at the loss of the role: {ended:?}");
    stage.key(InputEvent::Released);
    stage.speak(300).await;
    stage.key(InputEvent::Pressed);
    assert_eq!(stage.speak(1_000).await, 0, "pressed as a member");
    assert_eq!(stage.asked(), []);

    stage.key(InputEvent::Released);
    stage.set_role(Role::Admin).await;
    stage.speak(300).await;
    stage.key(InputEvent::Pressed);
    assert_eq!(stage.next_priority(salon).await, PriorityState::Priority);
    assert!(stage.speak(500).await >= 10, "admin again");
    stage.end().await;
    server.shutdown().await;
}

/// F431, F447: the loss of the role closes the microphone at once, even while
/// Alice's engine is held by a microphone that takes long to open.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lost_role_closes_the_microphone_without_waiting_for_the_engine() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut stage = Stage::set(&server, Activation::PushToTalk, LOUD).await;
    let salon = stage.salon;
    stage.key(InputEvent::Pressed);
    assert_eq!(stage.next_priority(salon).await, PriorityState::Priority);
    let named = DeviceChoice::Device("fake:test".into());
    let held = hold_the_opening(&stage.alice, named, &mut stage.sound).await;
    assert!(stage.speak(500).await >= 10, "witness, engine held");

    stage.set_role(Role::Member).await;
    stage.speak(400).await;
    assert_eq!(stage.speak(1_000).await, 0, "engine held");
    open_at_last(held, &stage.alice, &mut stage.sound).await;
    assert_eq!(stage.speak(1_000).await, 0, "engine free");
    stage.end().await;
    server.shutdown().await;
}

/// F431, F447: the role lost while disconnected is learned at the
/// reconnection, which rejoins voice without waiting for the engine: the key
/// opens nothing there either.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_role_lost_while_disconnected_closes_the_microphone_at_the_return() {
    let data = tempfile::tempdir().expect("temporary folder");
    let first = server(data.path()).await;
    let port = first.local_addr().port();
    let fake = FakeInput::default();
    let mut prefs = AudioPrefs::default();
    prefs.audio.activation = Activation::PushToTalk;
    prefs.priority_speaker = Some(KEY);
    let mut alice = Client::launch_with(prefs, Some(Box::new(fake.clone()))).await;
    alice.add_server(&first, "alice").await;
    first.shutdown().await;
    // The same server, where Alice will never have been promoted.
    let member = tempfile::tempdir().expect("temporary folder");
    for file in std::fs::read_dir(data.path()).expect("server data") {
        let file = file.expect("server file");
        if file.file_type().expect("file type").is_file() {
            std::fs::copy(file.path(), member.path().join(file.file_name())).expect("copy");
        }
    }
    let again = server_on(data.path(), port).await;
    let mut stage = Stage::joined(&again, alice, fake, LOUD).await;
    let salon = stage.salon;
    stage.key(InputEvent::Pressed);
    assert_eq!(stage.next_priority(salon).await, PriorityState::Priority);
    let named = DeviceChoice::Device("fake:test".into());
    let held = hold_the_opening(&stage.alice, named, &mut stage.sound).await;
    again.shutdown().await;

    let last = server_on(member.path(), port).await;
    let (mut carol, _dir) = reader(&last).await;
    let sent = stage.alice.app.sent().voice_frames();
    // Waits for the return of Alice in voice, then lets her speak.
    let back = async {
        if carol.welcome().server.voice_states.is_empty() {
            while !matches!(
                carol.next_message().await.expect("message"),
                ServerMessage::VoiceJoined { .. }
            ) {}
        }
    };
    tokio::time::timeout(WAIT, back).await.expect("Alice back");
    stage.speak(2_000).await;
    let after = stage.alice.app.sent().voice_frames();
    assert_eq!(after, sent, "engine held");
    open_at_last(held, &stage.alice, &mut stage.sound).await;
    assert_eq!(stage.speak(500).await, 0, "engine free");
    let _ = carol.close().await;
    stage.end().await;
    last.shutdown().await;
}
