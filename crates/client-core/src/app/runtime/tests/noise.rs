//! Réduction de bruit « Avancée » de bout en bout (F23, F126) : moteur
//! complet d'Alice contre un vrai serveur, niveau changé en cours d'appel
//! depuis les réglages. Le sinus continu d'Alice est, pour DeepFilterNet,
//! du bruit pur : Bob l'entend sans réduction, plus du tout avec « Avancée ».

use super::voice::{Sound, connected, hears_alice, join_salon, play_until, speaking};
use super::{Client, server};
use crate::app::intent::Intent;
use crate::audio::NoiseReduction;
use crate::audio::test_signals::rms;

/// La dernière demi-seconde entendue par Bob est muette.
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
    bob.wait("Bob connecté", connected).await;
    bob.wait("Alice dans le salon", |view| {
        speaking(view, "alice").is_some()
    })
    .await;

    // Sans réduction, Bob entend le sinus d'Alice.
    let mut heard = Vec::new();
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        Some(0.3),
        &mut heard,
        |_, heard| hears_alice(heard),
    )
    .await;

    // « Avancée » choisie en plein appel : le modèle se construit à part,
    // puis le sinus est étouffé ; aucun échantillon invalide n'arrive.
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

    // Retour à « Désactivée » : Bob entend de nouveau Alice.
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
