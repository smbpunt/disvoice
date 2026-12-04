//! Push-to-talk de bout en bout (F99, F102) : moteur complet d'Alice, avec
//! l'écoute de test de la touche, contre un vrai serveur. Sans appui, rien
//! ne part, même en parlant fort ; à l'appui, Bob l'entend.

use std::time::Duration;

use super::voice::{Sound, connected, hears_alice, join_salon, play_until, run_for, speaking};
use super::{Client, server};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::Intent;
use crate::audio::test_signals::rms;
use crate::audio::{Activation, FakeInput, InputBinding, InputEvent, MouseButton};

const KEY: InputBinding = InputBinding::Mouse(MouseButton::Back);

/// Attend que l'écoute suive `wanted`.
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
    // Hors du vocal, la touche n'est pas écoutée.
    assert_eq!(fake.watched(), None);

    join_salon(&mut alice).await;
    let mut alice_sound = Sound::open(&alice).await;
    join_salon(&mut bob).await;
    let mut bob_sound = Sound::open(&bob).await;
    bob.wait("Bob connecté", connected).await;
    bob.wait("Alice dans le salon", |view| {
        speaking(view, "alice").is_some()
    })
    .await;
    watched(&fake, Some(KEY)).await;

    // Alice parle fort sans appuyer : rien n'arrive chez Bob (passée la
    // première demi-seconde, où Bob entend son propre son d'arrivée).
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
    assert!(rms(&heard) < 1e-4, "entendu sans appui : {}", rms(&heard));

    // Appui : Bob l'entend et la voit parler.
    fake.send(InputEvent::Pressed);
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        Some(0.3),
        &mut heard,
        |view, heard| speaking(view, "alice") == Some(true) && hears_alice(heard),
    )
    .await;
    // Relâchement : la parole s'arrête, même si Alice continue.
    fake.send(InputEvent::Released);
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        Some(0.3),
        &mut heard,
        |view, _| speaking(view, "alice") == Some(false),
    )
    .await;

    // Hors du vocal, la touche n'est plus écoutée.
    alice.send(Intent::LeaveVoice);
    watched(&fake, None).await;
    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
