//! Cut by an admin down to the audio chain (F108), on test devices.
//! Against a real server: Bob, in push-to-talk key
//! pressed, is no longer heard once cut by Alice, nor after a
//! restart of his audio chain; restored, he is heard again. The
//! server also dropping the frames of a muted user, the plan →
//! engine link is checked apart, frames counted at the chain's output.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{Bitrate, ServerMute, UserId};
use tokio::sync::{broadcast, mpsc};

use super::admin::{member_id, redeem};
use super::push_to_talk::watched;
use super::voice::{Sound, connected, hears_alice, join_salon, play_until, run_for, speaking};
use super::{Client, card_voice, open_card, server};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::{Intent, Moderation};
use crate::app::model::AudioPlan;
use crate::app::runtime::audio::AudioDriver;
use crate::app::runtime::bridge::VoiceBridge;
use crate::audio::fake_device::{FakeDevices, FakeStream};
use crate::audio::test_signals::{rms, sine};
use crate::audio::{
    Activation, AdminMute, AudioSettings, CaptureSink, Devices, Duck, FakeInput, HeardShares,
    InputBinding, InputEvent, ListenVolume, MicKeys, MouseButton, NoiseReduction, PriorityRight,
    UnheardSettings,
};
use crate::servers::{VoiceIo, VoiceSender};
use crate::state::MicLock;
use crate::voice::OutgoingFrame;

const KEY: InputBinding = InputBinding::Mouse(MouseButton::Back);

/// Alice cuts or restores Bob from his card; Bob sees it.
pub(super) async fn server_mute(
    alice: &mut Client,
    bob: &mut Client,
    bob_id: UserId,
    mute: ServerMute,
) {
    alice.send(open_card(alice, bob_id));
    alice.wait("Bob's card", card_voice).await;
    alice.send(Intent::Moderate(Moderation::ServerMute(bob_id, mute)));
    alice.send(Intent::Cancel);
    let muted = mute == ServerMute::Muted;
    bob.wait("cut received by Bob", |view| {
        (view.controls.mic_lock == Some(MicLock::Admin)) == muted
    })
    .await;
}

/// Bob speaks loudly, key pressed: Alice hears nothing (after
/// half a second, the time for the jitter buffer to empty).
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
    assert!(rms(&heard) < 1e-4, "Bob heard while cut: {}", rms(&heard));
}

/// Bob speaks loudly, key pressed: Alice hears him and sees him speak.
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
    let token = server.admin_token().expect("first-start token");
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
    alice.wait("Alice connected", connected).await;
    alice
        .wait("Bob in the room", |view| speaking(view, "bob").is_some())
        .await;
    watched(&fake, Some(KEY)).await;
    fake.send(InputEvent::Pressed);
    heard(&mut bob_sound, (&mut alice_sound, &mut alice)).await;

    // Cut while he speaks: nothing goes out any more.
    server_mute(&mut alice, &mut bob, bob_id, ServerMute::Muted).await;
    silent(&mut bob_sound, &mut alice_sound).await;

    // Audio chain restarted (voice left then rejoined): still cut.
    bob.send(Intent::LeaveVoice);
    bob.wait("Bob hung up", |view| view.voice.is_none()).await;
    alice
        .wait("Bob left the room", |view| speaking(view, "bob").is_none())
        .await;
    join_salon(&mut bob).await;
    let mut bob_sound = Sound::open(&bob).await;
    watched(&fake, Some(KEY)).await;
    fake.send(InputEvent::Pressed);
    silent(&mut bob_sound, &mut alice_sound).await;

    // Restored: heard again, key still pressed.
    server_mute(&mut alice, &mut bob, bob_id, ServerMute::Unmuted).await;
    heard(&mut bob_sound, (&mut alice_sound, &mut alice)).await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Speaks loudly into the microphone for 400 ms, at real-time pace; returns the
/// number of frames output by the chain during that time.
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

/// Plan → engine link, without a server (the server also drops the frames
/// of a muted user: only this test tells apart the client's gate). Key
/// pressed: cut from the start, nothing comes out; restored, it comes out;
/// cut again while running, nothing any more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_audio_plan_closes_the_gate_of_the_engine() {
    let (fake, streams) = FakeDevices::new(&["test"], 48_000, 1);
    let devices = Arc::new(Devices {
        inputs: Box::new(fake.clone()),
        outputs: Box::new(fake),
    });
    let keys = MicKeys::new();
    keys.push_to_talk.apply(InputEvent::Pressed);
    let mut driver = AudioDriver::new(devices, keys);
    let (sender, mut frames) = broadcast::channel(256);
    let (_incoming, receiver) = mpsc::channel(8);
    let mut bridge = VoiceBridge::new(VoiceIo {
        outgoing: VoiceSender::new(sender),
        incoming: receiver,
    });
    let mut plan = AudioPlan {
        priority_right: PriorityRight::Denied,
        duck: Duck::Off,
        shares: HeardShares::default(),
        music: ListenVolume::default(),
        settings: AudioSettings {
            activation: Activation::PushToTalk,
            noise_reduction: NoiseReduction::Off,
            ..AudioSettings::default()
        },
        bitrate: Bitrate::DEFAULT,
        admin_mute: Some(AdminMute::Muted),
        unheard: UnheardSettings::default(),
        channel: None,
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
    plan.admin_mute = Some(AdminMute::Free);
    assert!(
        driver
            .reconcile(Some(plan.clone()), &mut bridge)
            .await
            .is_none()
    );
    assert!(frames_while_talking(&mut mic, &mut frames).await > 0);
    plan.admin_mute = Some(AdminMute::Muted);
    assert!(driver.reconcile(Some(plan), &mut bridge).await.is_none());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(frames_while_talking(&mut mic, &mut frames).await, 0);

    driver.stop(&mut bridge).await;
}
