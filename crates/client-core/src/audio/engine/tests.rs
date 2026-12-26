//! Tests of the running engine (real processing thread), on test
//! devices: the complete transmit → receive chain, and the settings.

use std::sync::{Arc, mpsc as std_mpsc};
use std::time::Duration;

use super::*;
use crate::audio::SAMPLE_RATE;
use crate::audio::clock::SystemClock;
use crate::audio::device::{Devices, PlaybackSource};
use crate::audio::fake_device::{FakeDevices, FakeStream, ShortCalls};
use crate::audio::input_ring::CaptureSink;
use crate::audio::settings::DeviceChoice;
use crate::audio::test_signals::{rising_zero_crossings, rms, sine_at};

const WAIT: Duration = Duration::from_secs(5);

fn identity(sample: f32) -> f32 {
    sample
}

/// Engine on test devices; also returns the simulated microphone and
/// speaker.
async fn engine(
    settings: AudioSettings,
    rate: u32,
    channels: u16,
) -> (
    AudioEngine,
    VoiceLink,
    CaptureSink,
    PlaybackSource,
    std_mpsc::Receiver<FakeStream>,
) {
    let (devices, streams) = FakeDevices::new(&["a", "b"], rate, channels);
    let devices = Arc::new(Devices {
        inputs: Box::new(devices.clone()),
        outputs: Box::new(devices),
    });
    let (clock, free) = (Arc::new(SystemClock::new()), AdminMute::Free);
    let keys = MicKeys::new();
    let (engine, link) =
        AudioEngine::start_with(settings, free, Bitrate::DEFAULT, devices, clock, keys)
            .await
            .unwrap();
    let Ok(FakeStream::Input { sink, .. }) = streams.recv_timeout(WAIT) else {
        panic!("microphone expected");
    };
    let Ok(FakeStream::Output { source, .. }) = streams.recv_timeout(WAIT) else {
        panic!("haut-parleur attendu");
    };
    (engine, link, sink, source, streams)
}

fn plain_settings() -> AudioSettings {
    AudioSettings {
        noise_reduction: NoiseReduction::Off,
        ..AudioSettings::default()
    }
}

#[tokio::test]
async fn voice_goes_from_one_microphone_to_another_speaker() {
    // Alice: stereo microphone at 44.1 kHz; Bob: mono speaker at 48 kHz.
    let (alice, mut alice_link, mut alice_mic, _, _streams_a) =
        engine(plain_settings(), 44_100, 2).await;
    let (bob, bob_link, _, mut bob_speaker, _streams_b) =
        engine(plain_settings(), SAMPLE_RATE, 1).await;
    let alice_id = UserId::new(1).unwrap();
    let voice = sine_at(440.0, 0.3, 44_100 * 2, 44_100);
    let mut heard = Vec::new();
    for chunk in voice.chunks(441) {
        let stereo: Vec<f32> = chunk.iter().flat_map(|&s| [s, s]).collect();
        alice_mic.write(&stereo, identity);
        while let Ok(frame) = alice_link.outgoing.try_recv() {
            let incoming = IncomingFrame {
                user_id: alice_id,
                rtp_time: frame.sequence * 960,
                payload: Arc::from(frame.payload),
            };
            bob_link.incoming.try_send(incoming).unwrap();
        }
        let mut out = [0.0; 480];
        bob_speaker.fill(&mut out, identity);
        heard.extend_from_slice(&out);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(*alice.speaking().borrow(), SpeakingState::Speaking);
    assert!((alice.level().borrow().dbfs() + 13.5).abs() < 1.5);
    // The last second heard by Bob: Alice's voice, at the right
    // pitch.
    let tail = &heard[heard.len() - 48_000..];
    assert!(rms(tail) > 0.1, "niveau entendu {}", rms(tail));
    let crossings = rising_zero_crossings(tail) as i64;
    assert!((crossings - 440).abs() <= 30, "{crossings} zero crossings");
    alice.stop().await;
    bob.stop().await;
}

#[tokio::test]
async fn settings_apply_while_running_and_are_kept_for_persistence() {
    let (mut engine, _link, _mic, _speaker, streams) =
        engine(AudioSettings::default(), SAMPLE_RATE, 1).await;
    let names: Vec<String> = engine
        .input_devices()
        .await
        .unwrap()
        .into_iter()
        .map(|device| device.name)
        .collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(engine.output_devices().await.unwrap().len(), 2);

    let unknown = DeviceChoice::Device("fake:zz".into());
    let refused = engine.set_input_device(unknown).await;
    assert!(matches!(refused, Err(AudioError::UnknownDevice(_))));
    assert_eq!(engine.settings().input, DeviceChoice::SystemDefault);
    let second = DeviceChoice::Device("fake:b".into());
    engine.set_input_device(second.clone()).await.unwrap();
    assert!(matches!(
        streams.recv_timeout(WAIT),
        Ok(FakeStream::Input { device, .. }) if device == "b"
    ));
    engine.set_output_device(second.clone()).await.unwrap();
    assert!(matches!(
        streams.recv_timeout(WAIT),
        Ok(FakeStream::Output { device, .. }) if device == "b"
    ));

    let user = UserId::new(3).unwrap();
    engine.set_gain(MicGain::from_db(6.0).unwrap()).unwrap();
    engine
        .set_threshold(VoiceThreshold::from_dbfs(-35.0).unwrap())
        .unwrap();
    engine.set_noise_reduction(NoiseReduction::Off).unwrap();
    engine.set_activation(Activation::PushToTalk).unwrap();
    engine.set_admin_mute(AdminMute::Muted).unwrap();
    engine.set_echo_cancellation(Toggle::Off).unwrap();
    engine.set_mute(MuteState::Deafened).unwrap();
    engine
        .set_user_volume(user, UserVolume::from_percent(150).unwrap())
        .unwrap();
    engine.set_bitrate(Bitrate::from_kbps(96).unwrap()).unwrap();
    engine
        .set_cue_volume(CueVolume::from_percent(30).unwrap())
        .unwrap();
    let expected = AudioSettings {
        input: second.clone(),
        output: second,
        threshold: VoiceThreshold::from_dbfs(-35.0).unwrap(),
        gain: MicGain::from_db(6.0).unwrap(),
        activation: Activation::PushToTalk,
        noise_reduction: NoiseReduction::Off,
        echo_cancellation: Toggle::Off,
        mute: MuteState::Deafened,
        cue_volume: CueVolume::from_percent(30).unwrap(),
        user_volumes: [(user, UserVolume::from_percent(150).unwrap())].into(),
        share_volume: UserVolume::NORMAL,
    };
    assert_eq!(engine.settings(), &expected);
    engine.stop().await;
}

/// F24: the volumes of another server replace all the previous ones.
#[tokio::test]
async fn all_user_volumes_are_replaced_at_once() {
    let (mut engine, _link, _mic, _speaker, _streams) =
        engine(AudioSettings::default(), SAMPLE_RATE, 1).await;
    let (first, second) = (UserId::new(1).unwrap(), UserId::new(2).unwrap());
    engine
        .set_user_volume(first, UserVolume::from_percent(50).unwrap())
        .unwrap();
    let replaced = [(second, UserVolume::from_percent(150).unwrap())].into();
    engine.set_user_volumes(replaced).unwrap();
    assert_eq!(engine.settings().user_volume(first), UserVolume::NORMAL);
    assert_eq!(engine.settings().user_volume(second).percent(), 150);
    engine.stop().await;
}

/// F58: on stop after a sound, the speaker stays open until
/// the whole sound has been read, then the engine stops by itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn finishing_lets_the_cue_play_in_full() {
    let (engine, _link, _mic, mut speaker, _streams) =
        engine(plain_settings(), SAMPLE_RATE, 1).await;
    engine.play_cue(CueKind::Left).unwrap();
    let finished = tokio::spawn(engine.finish());
    let mut heard = Vec::new();
    while !finished.is_finished() {
        let mut out = [0.0; 480];
        if speaker.fill_written(&mut out) {
            heard.extend_from_slice(&out);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // The sound starts with a zero (rise without click).
    let start = heard.iter().position(|sample| *sample != 0.0).unwrap() - 1;
    let expected = crate::audio::waveform(CueKind::Left);
    let factor = CueVolume::default().factor();
    let played = &heard[start..];
    assert!(played.len() >= expected.len(), "{} samples", played.len());
    for (sample, wanted) in played.iter().zip(expected.iter()) {
        assert!((sample - wanted * factor).abs() < 1e-5);
    }
}

#[tokio::test]
async fn an_unknown_device_prevents_the_start() {
    let (devices, _streams) = FakeDevices::new(&["a"], SAMPLE_RATE, 1);
    let devices = Arc::new(Devices {
        inputs: Box::new(devices.clone()),
        outputs: Box::new(devices),
    });
    let settings = AudioSettings {
        input: DeviceChoice::Device("fake:absent".into()),
        ..AudioSettings::default()
    };
    let result = AudioEngine::start_with(
        settings,
        AdminMute::Free,
        Bitrate::DEFAULT,
        devices,
        Arc::new(SystemClock::new()),
        MicKeys::new(),
    )
    .await;
    assert!(matches!(result, Err(AudioError::UnknownDevice(_))));
}

/// F22: moving to a speaker that does not take short calls reopens the
/// microphone too, and the voice goes on through the new streams.
#[tokio::test]
async fn both_devices_follow_a_speaker_without_short_calls() {
    let (fake, streams) = FakeDevices::new(&["a", "b"], SAMPLE_RATE, 1);
    let devices = Arc::new(Devices {
        inputs: Box::new(fake.clone()),
        outputs: Box::new(fake.with_short_calls("b", ShortCalls::OutOfRange)),
    });
    let (mut engine, mut link) = AudioEngine::start_with(
        plain_settings(),
        AdminMute::Free,
        Bitrate::DEFAULT,
        devices,
        Arc::new(SystemClock::new()),
        MicKeys::new(),
    )
    .await
    .unwrap();
    let opened = || match streams.recv_timeout(WAIT).unwrap() {
        FakeStream::Input {
            device,
            sink,
            calls,
        } => (device, calls, Some(sink)),
        FakeStream::Output { device, calls, .. } => (device, calls, None),
    };
    for _ in 0..2 {
        assert_eq!(opened().1, CallLength::Short);
    }
    let second = DeviceChoice::Device("fake:b".into());
    engine.set_output_device(second.clone()).await.unwrap();
    assert_eq!(engine.settings().output, second);
    let (speaker, microphone) = (opened(), opened());
    assert_eq!((speaker.0.as_str(), speaker.1), ("b", CallLength::System));
    assert_eq!(
        (microphone.0.as_str(), microphone.1),
        ("a", CallLength::System)
    );
    let mut microphone = microphone.2.expect("microphone reopened");
    // Once the thread has taken the new microphone.
    let voice = sine_at(440.0, 0.3, 48_000, SAMPLE_RATE);
    let sent = async {
        for chunk in voice.chunks(480).cycle() {
            microphone.write(chunk, identity);
            if link.outgoing.try_recv().is_ok() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(WAIT, sent).await.expect("voice sent");
    engine.stop().await;
}
