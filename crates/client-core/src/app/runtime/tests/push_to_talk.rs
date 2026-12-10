//! Push-to-talk end to end (F99, F102): Alice's complete engine, with
//! the test key listener, against a real server. Without a press, nothing
//! goes out, even speaking loudly; on a press, Bob hears her.

use std::time::Duration;

use super::voice::{Sound, connected, hears_alice, join_salon, play_until, run_for, speaking};
use super::{Client, server};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::Intent;
use crate::audio::test_signals::rms;
use crate::audio::{Activation, FakeInput, InputBinding, InputEvent, MouseButton};

const KEY: InputBinding = InputBinding::Mouse(MouseButton::Back);

/// Waits for the listener to follow `wanted`.
pub(super) async fn watched(fake: &FakeInput, wanted: Option<InputBinding>) {
    let deadline = tokio::time::Instant::now() + super::WAIT;
    while fake.watched() != wanted {
        assert!(
            tokio::time::Instant::now() < deadline,
            "touche suivie : {wanted:?}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn push_to_talk_sends_nothing_without_the_key() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let fake = FakeInput::default();
    let mut prefs = AudioPrefs::default();
    prefs.audio.activation = Activation::PushToTalk;
    prefs.push_to_talk = Some(KEY);
    let mut alice = Client::launch_with(prefs, Some(Box::new(fake.clone()))).await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    // Outside voice, the key is not listened to.
    assert_eq!(fake.watched(), None);

    join_salon(&mut alice).await;
    let mut alice_sound = Sound::open(&alice).await;
    join_salon(&mut bob).await;
    let mut bob_sound = Sound::open(&bob).await;
    bob.wait("Bob connected", connected).await;
    bob.wait("Alice in the room", |view| {
        speaking(view, "alice").is_some()
    })
    .await;
    watched(&fake, Some(KEY)).await;

    // Alice speaks loudly without pressing: nothing arrives at Bob's (after
    // the first half-second, where Bob hears his own arrival sound).
    let mut heard = Vec::new();
    run_for(
        &mut alice_sound,
        &mut bob_sound,
        Some(0.3),
        Duration::from_millis(500),
        &mut heard,
    )
    .await;
    heard.clear();
    run_for(
        &mut alice_sound,
        &mut bob_sound,
        Some(0.3),
        Duration::from_millis(1_500),
        &mut heard,
    )
    .await;
    assert_eq!(speaking(&bob.views.borrow(), "alice"), Some(false));
    assert!(rms(&heard) < 1e-4, "heard without a press: {}", rms(&heard));

    // Press: Bob hears her and sees her speak.
    fake.send(InputEvent::Pressed);
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        Some(0.3),
        &mut heard,
        |view, heard| speaking(view, "alice") == Some(true) && hears_alice(heard),
    )
    .await;
    // Release: speech stops, even if Alice keeps going.
    fake.send(InputEvent::Released);
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        Some(0.3),
        &mut heard,
        |view, _| speaking(view, "alice") == Some(false),
    )
    .await;

    // Outside voice, the key is no longer listened to.
    alice.send(Intent::LeaveVoice);
    watched(&fake, None).await;
    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
