//! Headset muted down to the speaker (F138): a real event of my voice
//! channel is not heard, and a sound accepted headset open but still
//! waiting for the audio chain is dropped if the headset is muted before
//! the chain starts.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::Bitrate;
use tokio::sync::{broadcast, mpsc};

use super::Client;
use super::alerts::{heard_once, in_salon, server};
use crate::app::intent::Intent;
use crate::app::model::AudioPlan;
use crate::app::runtime::audio::AudioDriver;
use crate::app::runtime::bridge::VoiceBridge;
use crate::audio::fake_device::{FakeDevices, FakeStream};
use crate::audio::test_signals::rms;
use crate::audio::{
    AdminMute, AudioSettings, CueKind, Devices, Duck, HeardShares, LevelDisplay, MicKeys,
    MuteState, NoiseReduction, PlaybackSource, PriorityRight, UnheardSettings,
};
use crate::servers::{VoiceIo, VoiceSender};

/// What the speaker plays during `length`, read as it comes.
async fn heard_for(speaker: &mut PlaybackSource, length: Duration) -> Vec<f32> {
    let deadline = tokio::time::Instant::now() + length;
    let mut heard = Vec::new();
    while tokio::time::Instant::now() < deadline {
        let mut block = [0.0; 240];
        speaker.fill(&mut block, |sample| sample);
        heard.extend_from_slice(&block);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    heard
}

/// F138: headset muted in voice, Bob's arrival and departure in my channel
/// are not heard; headset reopened, his next departure is.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_arrival_is_not_heard_headset_muted() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    let mut sound = in_salon(&mut alice).await;
    alice.send(Intent::ToggleDeafen);
    heard_once(&mut sound, CueKind::Deafened).await;

    let mut bob = Client::launch().await;
    bob.add_server(&server, "bob").await;
    let _bob_sound = in_salon(&mut bob).await;
    // Bob is in: the arrival would have been heard well within this time.
    let heard = heard_for(&mut sound.speaker, Duration::from_millis(1_000)).await;
    assert_eq!(rms(&heard), 0.0, "arrival heard headset muted");

    alice.send(Intent::ToggleDeafen);
    heard_once(&mut sound, CueKind::Undeafened).await;
    bob.send(Intent::LeaveVoice);
    heard_once(&mut sound, CueKind::Left).await;
    for client in [alice, bob] {
        client.shutdown().await;
    }
    server.shutdown().await;
}

/// Audio chain started for `settings`, after an arrival sound accepted
/// headset open: what its speaker plays in the first 600 ms.
async fn pending_arrival_with(settings: AudioSettings) -> Vec<f32> {
    let (fake, streams) = FakeDevices::new(&["test"], 48_000, 1);
    let devices = Arc::new(Devices {
        inputs: Box::new(fake.clone()),
        outputs: Box::new(fake),
    });
    let mut driver = AudioDriver::new(devices, MicKeys::new());
    let (sender, _frames) = broadcast::channel(256);
    let (_incoming, receiver) = mpsc::channel(8);
    let mut bridge = VoiceBridge::new(VoiceIo {
        outgoing: VoiceSender::new(sender),
        incoming: receiver,
    });
    driver.cue(CueKind::Joined, &AudioSettings::default());
    let plan = AudioPlan {
        priority_right: PriorityRight::Denied,
        duck: Duck::Off,
        shares: HeardShares::default(),
        settings,
        bitrate: Bitrate::DEFAULT,
        admin_mute: Some(AdminMute::Free),
        unheard: UnheardSettings::default(),
        level: LevelDisplay::Hidden,
        channel: None,
    };
    assert!(driver.reconcile(Some(plan), &mut bridge).await.is_none());
    let mut speaker = loop {
        match streams.recv_timeout(super::WAIT) {
            Ok(FakeStream::Output { source, .. }) => break source,
            Ok(FakeStream::Input { .. }) => {}
            Err(error) => panic!("speaker expected: {error}"),
        }
    };
    let heard = heard_for(&mut speaker, Duration::from_millis(600)).await;
    driver.stop(&mut bridge).await;
    heard
}

/// F138: the arrival sound waits for the audio chain; headset muted in
/// the meantime, it is dropped when the chain starts; headset open, it
/// is played.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pending_cue_is_dropped_when_the_headset_is_muted() {
    let open = AudioSettings {
        noise_reduction: NoiseReduction::Off,
        ..AudioSettings::default()
    };
    let deafened = AudioSettings {
        mute: MuteState::Deafened,
        ..open.clone()
    };
    assert_eq!(rms(&pending_arrival_with(deafened).await), 0.0);
    assert!(rms(&pending_arrival_with(open).await) > 0.01);
}
