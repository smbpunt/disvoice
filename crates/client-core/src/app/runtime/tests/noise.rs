//! "Advanced" noise reduction end to end (F23, F126): Alice's complete
//! engine against a real server, level changed mid-call
//! from the settings. Alice's continuous sine is, for DeepFilterNet,
//! pure noise: Bob hears it without reduction, not at all with "Advanced".

use super::voice::{Sound, connected, hears_alice, join_salon, play_until, speaking};
use super::{Client, server};
use crate::app::intent::Intent;
use crate::audio::NoiseReduction;
use crate::audio::test_signals::rms;

/// The last half-second heard by Bob is silent.
fn silent(heard: &[f32]) -> bool {
    heard.len() >= 24_000 && rms(&heard[heard.len() - 24_000..]) < 0.005
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn advanced_noise_reduction_is_applied_mid_call_by_the_full_engine() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut alice).await;
    let mut alice_sound = Sound::open(&alice).await;
    join_salon(&mut bob).await;
    let mut bob_sound = Sound::open(&bob).await;
    bob.wait("Bob connected", connected).await;
    bob.wait("Alice in the room", |view| {
        speaking(view, "alice").is_some()
    })
    .await;

    // Without reduction, Bob hears Alice's sine.
    let mut heard = Vec::new();
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        Some(0.3),
        &mut heard,
        |_, heard| hears_alice(heard),
    )
    .await;

    // "Advanced" chosen mid-call: the model is built apart,
    // then the sine is smothered; no invalid sample arrives.
    alice.send(Intent::OpenSettings);
    alice.send(Intent::SetNoiseReduction(NoiseReduction::Advanced));
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        Some(0.3),
        &mut heard,
        |_, heard| silent(heard),
    )
    .await;

    // Back to "Disabled": Bob hears Alice again.
    alice.send(Intent::SetNoiseReduction(NoiseReduction::Off));
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        Some(0.3),
        &mut heard,
        |_, heard| hears_alice(heard),
    )
    .await;
    assert!(heard.iter().all(|sample| sample.is_finite()));

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
