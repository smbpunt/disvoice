//! Coupure par un admin jusqu'à la chaîne audio (F108), sur périphériques
//! de test. Contre un vrai serveur : Bob, en push-to-talk touche
//! enfoncée, n'est plus entendu une fois coupé par Alice, ni après un
//! redémarrage de sa chaîne audio ; rétabli, il l'est de nouveau. Le
//! serveur jetant lui aussi les trames d'un coupé, le maillon plan →
//! moteur est vérifié à part, trames comptées à la sortie de la chaîne.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{Bitrate, ServerMute, UserId};
use tokio::sync::{broadcast, mpsc};

use super::admin::{member_id, redeem};
use super::push_to_talk::watched;
use super::voice::{Sound, connected, hears_alice, join_salon, play_until, run_for, speaking};
use super::{Client, server};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::{Intent, Moderation};
use crate::app::model::AudioPlan;
use crate::app::runtime::audio::AudioDriver;
use crate::app::runtime::bridge::VoiceBridge;
use crate::app::view::ModalView;
use crate::audio::fake_device::{FakeDevices, FakeStream};
use crate::audio::test_signals::{rms, sine};
use crate::audio::{
    Activation, AdminMute, AudioSettings, CaptureSink, Devices, FakeInput, InputBinding,
    InputEvent, KeyState, MouseButton, NoiseReduction,
};
use crate::servers::{VoiceIo, VoiceSender};
use crate::voice::OutgoingFrame;

const KEY: InputBinding = InputBinding::Mouse(MouseButton::Back);

/// Alice coupe ou rétablit Bob depuis sa fiche ; Bob le voit.
async fn server_mute(alice: &mut Client, bob: &mut Client, bob_id: UserId, mute: ServerMute) {
    alice.send(Intent::OpenUser(bob_id));
    alice
        .wait(
            "fiche de Bob",
            |view| matches!(&view.modal, Some(ModalView::User(card)) if card.moderation.is_some()),
        )
        .await;
    alice.send(Intent::Moderate(Moderation::ServerMute(bob_id, mute)));
    alice.send(Intent::Cancel);
    let muted = mute == ServerMute::Muted;
    bob.wait("coupure reçue par Bob", |view| {
        view.controls.server_muted == muted
    })
    .await;
}

/// Bob parle fort, touche enfoncée : Alice n'entend rien (passée une
/// demi-seconde, le temps que le tampon de gigue se vide).
async fn silent(bob: &mut Sound, alice: &mut Sound) {
    let mut heard = Vec::new();
    run_for(
        bob,
        alice,
        Some(0.3),
        Duration::from_millis(500),
        &mut heard,
    )
    .await;
    heard.clear();
    run_for(
        bob,
        alice,
        Some(0.3),
        Duration::from_millis(1_500),
        &mut heard,
    )
    .await;
    assert!(rms(&heard) < 1e-4, "Bob entendu coupé : {}", rms(&heard));
}

/// Bob parle fort, touche enfoncée : Alice l'entend et le voit parler.
async fn heard(bob: &mut Sound, alice: (&mut Sound, &mut Client)) {
    let mut heard = Vec::new();
    play_until(bob, alice, Some(0.3), &mut heard, |view, heard| {
        speaking(view, "bob") == Some(true) && hears_alice(heard)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_muted_user_sends_no_frame_even_with_the_key_down() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("jeton du premier démarrage");
    let fake = FakeInput::default();
    let mut prefs = AudioPrefs::default();
    prefs.audio.activation = Activation::PushToTalk;
    prefs.push_to_talk = Some(KEY);
    let mut alice = Client::launch().await;
    let mut bob = Client::launch_with(prefs, Some(Box::new(fake.clone()))).await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    redeem(&mut alice, &token.to_hex()).await;
    let bob_id = member_id(&mut alice, "bob").await;
    alice.send(Intent::Cancel);

    join_salon(&mut alice).await;
    let mut alice_sound = Sound::open(&alice).await;
    join_salon(&mut bob).await;
    let mut bob_sound = Sound::open(&bob).await;
    alice.wait("Alice connectée", connected).await;
    alice
        .wait("Bob dans le salon", |view| speaking(view, "bob").is_some())
        .await;
    watched(&fake, Some(KEY)).await;
    fake.send(InputEvent::Pressed);
    heard(&mut bob_sound, (&mut alice_sound, &mut alice)).await;

    // Coupé pendant qu'il parle : plus rien ne part.
    server_mute(&mut alice, &mut bob, bob_id, ServerMute::Muted).await;
    silent(&mut bob_sound, &mut alice_sound).await;

    // Chaîne audio redémarrée (vocal quitté puis rejoint) : toujours coupé.
    bob.send(Intent::LeaveVoice);
    bob.wait("Bob a raccroché", |view| view.voice.is_none())
        .await;
    alice
        .wait("Bob sorti du salon", |view| speaking(view, "bob").is_none())
        .await;
    join_salon(&mut bob).await;
    let mut bob_sound = Sound::open(&bob).await;
    watched(&fake, Some(KEY)).await;
    fake.send(InputEvent::Pressed);
    silent(&mut bob_sound, &mut alice_sound).await;

    // Rétabli : de nouveau entendu, touche toujours enfoncée.
    server_mute(&mut alice, &mut bob, bob_id, ServerMute::Unmuted).await;
    heard(&mut bob_sound, (&mut alice_sound, &mut alice)).await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Parle fort au micro pendant 400 ms, au rythme du temps réel ; rend le
/// nombre de trames sorties de la chaîne pendant ce temps.
async fn frames_while_talking(
    mic: &mut CaptureSink,
    frames: &mut broadcast::Receiver<OutgoingFrame>,
) -> usize {
    while frames.try_recv().is_ok() {}
    let voice = sine(440.0, 0.3, 480);
    for _ in 0..40 {
        mic.write(&voice, |sample| sample);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let mut count = 0;
    while frames.try_recv().is_ok() {
        count += 1;
    }
    count
}

/// Maillon plan → moteur, sans serveur (le serveur jette aussi les trames
/// d'un coupé : seul ce test distingue la porte du client). Touche
/// enfoncée : coupé dès le démarrage, rien ne sort ; rétabli, ça sort ;
/// recoupé en marche, plus rien.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_audio_plan_closes_the_gate_of_the_engine() {
    let (fake, streams) = FakeDevices::new(&["test"], 48_000, 1);
    let devices = Arc::new(Devices {
        inputs: Box::new(fake.clone()),
        outputs: Box::new(fake),
    });
    let key = KeyState::new();
    key.apply(InputEvent::Pressed);
    let mut driver = AudioDriver::new(devices, key);
    let (sender, mut frames) = broadcast::channel(256);
    let (_incoming, receiver) = mpsc::channel(8);
    let mut bridge = VoiceBridge::new(VoiceIo {
        outgoing: VoiceSender::new(sender),
        incoming: receiver,
    });
    let mut plan = AudioPlan {
        settings: AudioSettings {
            activation: Activation::PushToTalk,
            noise_reduction: NoiseReduction::Off,
            ..AudioSettings::default()
        },
        bitrate: Bitrate::DEFAULT,
        admin_mute: AdminMute::Muted,
    };
    assert!(
        driver
            .reconcile(Some(plan.clone()), &mut bridge)
            .await
            .is_none()
    );
    let Ok(FakeStream::Input { sink: mut mic, .. }) = streams.recv_timeout(super::WAIT) else {
        panic!("micro attendu");
    };

    assert_eq!(frames_while_talking(&mut mic, &mut frames).await, 0);
    plan.admin_mute = AdminMute::Free;
    assert!(
        driver
            .reconcile(Some(plan.clone()), &mut bridge)
            .await
            .is_none()
    );
    assert!(frames_while_talking(&mut mic, &mut frames).await > 0);
    plan.admin_mute = AdminMute::Muted;
    assert!(driver.reconcile(Some(plan), &mut bridge).await.is_none());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(frames_while_talking(&mut mic, &mut frames).await, 0);

    driver.stop(&mut bridge).await;
}
