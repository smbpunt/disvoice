//! Microphone closed end to end (F447), against a real server: Alice speaks
//! loudly for 3 s, her client sends no voice frame, Bob receives nothing and
//! the server hears nothing of it, not even a message. Everything is counted
//! at Alice's, where it leaves her machine. Before and after, microphone
//! open, the same voice goes out and Bob hears it. Alice's own client tells
//! her that nobody hears her (F442), and nobody else.

use std::time::Duration;

use disvoice_protocol::{ClientMessage, SelfVoice, ServerMute};

use super::admin::{member_id, redeem};
use super::admin_mute::server_mute;
use super::push_to_talk::watched;
use super::voice::{Sound, connected, hears_alice, join_salon, play_until, run_for, speaking};
use super::{Client, server};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::Intent;
use crate::audio::test_signals::rms;
use crate::audio::{Activation, FakeInput, InputBinding, InputEvent, MouseButton};

const KEY: InputBinding = InputBinding::Mouse(MouseButton::Back);

/// Alice's voice.
const LOUD: Option<f32> = Some(0.3);

/// Alice and Bob in the same voice channel.
struct Call {
    alice: Client,
    bob: Client,
    alice_sound: Sound,
    bob_sound: Sound,
    heard: Vec<f32>,
}

impl Call {
    /// Both already added to the server.
    async fn join(mut alice: Client, mut bob: Client) -> Self {
        join_salon(&mut alice).await;
        let alice_sound = Sound::open(&alice).await;
        join_salon(&mut bob).await;
        let bob_sound = Sound::open(&bob).await;
        bob.wait("Bob connected", connected).await;
        bob.wait("Alice in the room", |view| {
            speaking(view, "alice").is_some()
        })
        .await;
        Self {
            alice,
            bob,
            alice_sound,
            bob_sound,
            heard: Vec::new(),
        }
    }

    fn frames(&self) -> u64 {
        self.alice.app.sent().voice_frames()
    }

    async fn play(&mut self, voice: Option<f32>, ms: u64) {
        let span = Duration::from_millis(ms);
        run_for(
            &mut self.alice_sound,
            &mut self.bob_sound,
            voice,
            span,
            &mut self.heard,
        )
        .await;
    }

    /// Witness: Alice speaks, her frames go out, Bob hears her.
    async fn is_heard(&mut self) {
        let before = self.frames();
        let alerts = self.alice.app.unheard_alerts();
        play_until(
            &mut self.alice_sound,
            (&mut self.bob_sound, &mut self.bob),
            LOUD,
            &mut self.heard,
            |view, heard| speaking(view, "alice") == Some(true) && hears_alice(heard),
        )
        .await;
        assert!(self.frames() >= before + 10, "frames counted at Alice's");
        assert_eq!(self.alice.app.unheard_alerts(), alerts, "alert, heard");
        self.alice
            .wait("alert off", |view| view.controls.unheard.is_none())
            .await;
    }

    /// Alice goes quiet; what she has sent so far is forgotten.
    async fn falls_silent(&mut self) {
        play_until(
            &mut self.alice_sound,
            (&mut self.bob_sound, &mut self.bob),
            None,
            &mut self.heard,
            |view, _| speaking(view, "alice") == Some(false),
        )
        .await;
        self.play(None, 500).await;
        self.alice.app.sent().take_messages();
    }

    /// Microphone closed, Alice speaks loudly for 3 s: no frame leaves, Bob
    /// hears nothing and does not see her speak; she is alerted once. Returns the messages sent
    /// since [`Self::falls_silent`].
    async fn says_nothing(&mut self) -> Vec<ClientMessage> {
        let before = self.frames();
        let alerts = self.alice.app.unheard_alerts();
        // Bob may first hear the interface sound of his own action.
        self.play(LOUD, 500).await;
        self.heard.clear();
        self.play(LOUD, 3_000).await;
        assert_eq!(self.frames(), before, "frames sent, microphone closed");
        let level = rms(&self.heard);
        assert!(level < 1e-4, "Alice heard, microphone closed: {level}");
        assert_eq!(speaking(&self.bob.views.borrow(), "alice"), Some(false));
        assert_eq!(self.alice.app.unheard_alerts(), alerts + 1, "alerts");
        let shown = self.alice.views.borrow().controls.unheard.clone();
        assert!(shown.is_some(), "the microphone button blinks");
        self.alice.app.sent().take_messages()
    }

    async fn end(self) {
        self.alice.shutdown().await;
        self.bob.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_muted_microphone_sends_neither_a_frame_nor_a_message() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, mut bob) = (Client::launch().await, Client::launch().await);
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    let mut call = Call::join(alice, bob).await;
    call.is_heard().await;
    call.falls_silent().await;

    call.alice.send(Intent::ToggleMic);
    call.alice
        .wait("microphone muted", |view| view.controls.mic_muted)
        .await;
    // Only the announcement of the cut, nothing after it.
    let sent = call.says_nothing().await;
    let announced = ClientMessage::SetSelfVoice {
        state: SelfVoice::Muted,
    };
    assert_eq!(sent, [announced]);

    call.alice.send(Intent::ToggleMic);
    call.is_heard().await;
    call.end().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_released_key_sends_neither_a_frame_nor_a_message() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let fake = FakeInput::default();
    let mut prefs = AudioPrefs::default();
    prefs.audio.activation = Activation::PushToTalk;
    prefs.push_to_talk = Some(KEY);
    let mut alice = Client::launch_with(prefs, Some(Box::new(fake.clone()))).await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    let mut call = Call::join(alice, bob).await;
    watched(&fake, Some(KEY)).await;
    fake.send(InputEvent::Pressed);
    call.is_heard().await;

    fake.send(InputEvent::Released);
    call.falls_silent().await;
    assert_eq!(call.says_nothing().await, []);

    fake.send(InputEvent::Pressed);
    call.is_heard().await;
    call.end().await;
    server.shutdown().await;
}

/// Counted at Alice's: the server would drop her frames anyway.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_admin_mute_sends_neither_a_frame_nor_a_message() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let (mut alice, mut bob) = (Client::launch().await, Client::launch().await);
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    redeem(&mut bob, &token.to_hex()).await;
    let alice_id = member_id(&mut bob, "alice").await;
    bob.send(Intent::Cancel);
    let mut call = Call::join(alice, bob).await;
    call.is_heard().await;
    call.falls_silent().await;

    let (alice, bob) = (&mut call.alice, &mut call.bob);
    server_mute(bob, alice, alice_id, ServerMute::Muted).await;
    assert_eq!(call.says_nothing().await, []);

    let (alice, bob) = (&mut call.alice, &mut call.bob);
    server_mute(bob, alice, alice_id, ServerMute::Unmuted).await;
    call.is_heard().await;
    call.end().await;
    server.shutdown().await;
}
