//! F443, F444: from the plan to the engine and back, without a server: who
//! is there and in which channel decides whether my lost voice alerts.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{Bitrate, ChannelId};
use tokio::sync::{broadcast, mpsc};

use crate::app::model::AudioPlan;
use crate::app::runtime::audio::{AudioDriver, AudioEvent};
use crate::app::runtime::bridge::VoiceBridge;
use crate::audio::fake_device::{FakeDevices, FakeStream};
use crate::audio::test_signals::sine;
use crate::audio::{
    AdminMute, AudioSettings, CaptureSink, Company, Devices, Duck, HeardShares, Level,
    LevelDisplay, MicKeys, MuteState, NoiseReduction, PriorityRight, UnheardSettings,
};
use crate::servers::{ServerId, VoiceIo, VoiceSender};

/// Speaks at real-time pace, up to `ms`; true as soon as the alert comes.
async fn alerted(driver: &mut AudioDriver, mic: &mut CaptureSink, ms: u64) -> bool {
    let voice = sine(440.0, 0.3, 480);
    let mut pace = tokio::time::interval(Duration::from_millis(10));
    for _ in 0..ms / 10 {
        tokio::select! {
            event = driver.next_event() => {
                assert!(matches!(event, AudioEvent::Unheard), "{event:?}");
                return true;
            }
            _ = pace.tick() => mic.write(&voice, |sample| sample),
        }
    }
    false
}

fn channel(id: u64) -> Option<(ServerId, ChannelId)> {
    Some((ServerId(1), ChannelId::new(id).unwrap()))
}

fn muted_in_company() -> AudioPlan {
    AudioPlan {
        settings: AudioSettings {
            mute: MuteState::MicMuted,
            noise_reduction: NoiseReduction::Off,
            ..AudioSettings::default()
        },
        bitrate: Bitrate::DEFAULT,
        admin_mute: Some(AdminMute::Free),
        unheard: UnheardSettings {
            company: Company::Accompanied,
            ..UnheardSettings::default()
        },
        level: LevelDisplay::Hidden,
        priority_right: PriorityRight::Denied,
        duck: Duck::Off,
        shares: HeardShares::default(),
        channel: channel(1),
    }
}

/// Audio chain started on `plan`, with its microphone.
async fn started(plan: &AudioPlan) -> (AudioDriver, VoiceBridge, CaptureSink) {
    let (fake, streams) = FakeDevices::new(&["test"], 48_000, 1);
    let devices = Arc::new(Devices {
        inputs: Box::new(fake.clone()),
        outputs: Box::new(fake),
    });
    let mut driver = AudioDriver::new(devices, MicKeys::new());
    let (sender, _) = broadcast::channel(256);
    let (_, incoming) = mpsc::channel(8);
    let mut bridge = VoiceBridge::new(VoiceIo {
        outgoing: VoiceSender::new(sender),
        incoming,
    });
    follow(&mut driver, &mut bridge, plan).await;
    let Ok(FakeStream::Input { sink, .. }) = streams.recv_timeout(super::WAIT) else {
        panic!("microphone expected");
    };
    (driver, bridge, sink)
}

async fn follow(driver: &mut AudioDriver, bridge: &mut VoiceBridge, plan: &AudioPlan) {
    let report = driver.reconcile(Some(plan.clone()), bridge).await;
    assert!(report.is_none(), "{report:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_audio_plan_says_when_a_lost_voice_alerts() {
    let mut plan = muted_in_company();
    let (mut driver, mut bridge, mut mic) = started(&plan).await;
    assert!(alerted(&mut driver, &mut mic, 10_000).await, "from start");

    // The other one leaves, then I change channel: alone, no alert.
    plan.unheard.company = Company::Alone;
    plan.channel = channel(2);
    follow(&mut driver, &mut bridge, &plan).await;
    assert!(!alerted(&mut driver, &mut mic, 2_500).await, "alone");

    // Someone arrives: the cut of this channel has not been told yet.
    plan.unheard.company = Company::Accompanied;
    follow(&mut driver, &mut bridge, &plan).await;
    assert!(alerted(&mut driver, &mut mic, 10_000).await, "company");
    assert!(!alerted(&mut driver, &mut mic, 2_500).await, "same cut");

    plan.channel = channel(1);
    follow(&mut driver, &mut bridge, &plan).await;
    assert!(alerted(&mut driver, &mut mic, 10_000).await, "new channel");
    driver.stop(&mut bridge).await;
}

/// F109, F444, F447: muted by an admin, the server has not put me back in
/// voice yet after a reconnection. The microphone stays closed (no speech:
/// [`alerted`] refuses any other event) and it is still the same cut.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reconnection_leaves_the_admin_mute_in_place() {
    let mut plan = muted_in_company();
    plan.settings.mute = MuteState::Open;
    plan.admin_mute = Some(AdminMute::Muted);
    let (mut driver, mut bridge, mut mic) = started(&plan).await;
    assert!(alerted(&mut driver, &mut mic, 10_000).await, "first cut");

    for told in [None, Some(AdminMute::Muted)] {
        plan.admin_mute = told;
        follow(&mut driver, &mut bridge, &plan).await;
        assert!(!alerted(&mut driver, &mut mic, 2_500).await, "{told:?}");
    }
    driver.stop(&mut bridge).await;
}

/// F20, F21: headset muted, the chain stops measuring the microphone, and
/// measures it again as soon as the audio tab shows its level.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_audio_plan_says_when_the_level_is_shown() {
    let mut plan = muted_in_company();
    plan.settings.mute = MuteState::Deafened;
    let (fake, streams) = FakeDevices::new(&["test"], 48_000, 1);
    let devices = Arc::new(Devices {
        inputs: Box::new(fake.clone()),
        outputs: Box::new(fake),
    });
    let mut driver = AudioDriver::new(devices, MicKeys::new());
    let (sender, _) = broadcast::channel(256);
    let (_, incoming) = mpsc::channel(8);
    let mut bridge = VoiceBridge::new(VoiceIo {
        outgoing: VoiceSender::new(sender),
        incoming,
    });
    follow(&mut driver, &mut bridge, &plan).await;
    let Ok(FakeStream::Input { mut sink, .. }) = streams.recv_timeout(super::WAIT) else {
        panic!("microphone expected");
    };
    let Ok(FakeStream::Output { mut source, .. }) = streams.recv_timeout(super::WAIT) else {
        panic!("speaker expected");
    };
    let voice = sine(440.0, 0.3, 480);
    for (display, measured) in [
        (LevelDisplay::Hidden, false),
        (LevelDisplay::Shown, true),
        (LevelDisplay::Hidden, false),
    ] {
        plan.level = display;
        follow(&mut driver, &mut bridge, &plan).await;
        let reached = async {
            while (driver.level() > Some(Level::SILENCE)) != measured {
                sink.write(&voice, |sample| sample);
                source.fill(&mut [0.0; 480], |sample| sample);
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let reached = tokio::time::timeout(super::WAIT, reached).await;
        assert!(reached.is_ok(), "{display:?}");
    }
    driver.stop(&mut bridge).await;
}
