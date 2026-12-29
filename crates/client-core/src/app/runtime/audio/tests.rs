//! A level clicked again, down to the reducers of the running chain (F126).

use std::time::{Duration, Instant};

use disvoice_protocol::Bitrate;
use tokio::time::timeout;

use super::*;
use crate::audio::fake_device::{FakeDevices, FakeStream};

const WAIT: Duration = Duration::from_secs(20);

/// Next state of the noise reduction, the microphone delivering silence.
async fn noise(driver: &mut AudioDriver, mic: &mut FakeStream) -> NoiseStatus {
    let FakeStream::Input { sink, .. } = mic else {
        panic!("microphone expected");
    };
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        sink.write(&[0.0; 480], |sample| sample);
        let event = timeout(Duration::from_millis(5), driver.next_event()).await;
        if let Ok(AudioEvent::Noise(status)) = event {
            return status;
        }
    }
    panic!("no change of the noise reduction");
}

#[tokio::test]
async fn a_level_clicked_again_is_tried_again_by_the_running_chain() {
    let (fake, streams) = FakeDevices::new(&["a"], 48_000, 1);
    let devices = Arc::new(Devices {
        inputs: Box::new(fake.clone()),
        outputs: Box::new(fake),
    });
    let keys = MicKeys::new();
    let mut driver = AudioDriver::new(Arc::clone(&devices), keys.clone());
    // Without a chain, nothing to try again.
    driver.retry_noise_reduction();
    let (mut engine, _link) = AudioEngine::start_on(
        AudioSettings::default(),
        Default::default(),
        Bitrate::DEFAULT,
        devices,
        keys,
    )
    .await
    .unwrap();
    let mut mic = streams.recv_timeout(WAIT).unwrap();
    let machine = engine.simulate_noise_reduction();
    let plan = AudioPlan {
        settings: engine.settings().clone(),
        bitrate: Bitrate::DEFAULT,
        admin_mute: None,
        priority_right: Default::default(),
        duck: Default::default(),
        shares: Default::default(),
        music: Default::default(),
        unheard: Default::default(),
        channel: None,
    };
    driver.running = Some(Running::new(engine, plan));

    assert_eq!(
        noise(&mut driver, &mut mic).await,
        NoiseStatus::AdvancedFailed
    );
    machine.breaks_the_model(false);
    driver.retry_noise_reduction();
    assert_eq!(noise(&mut driver, &mut mic).await, NoiseStatus::AsChosen);
    assert_eq!(machine.builds(), 2);
}
