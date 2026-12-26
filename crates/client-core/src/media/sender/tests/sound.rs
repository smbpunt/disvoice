//! What the viewers hear of a shared source: its sound, or silence.

use std::sync::Arc;
use std::time::Duration;

use super::super::{SharedSound, SoundSwitch};
use super::rig::{FULL, Hand, Notebook, Rig, prepare, until};
use crate::audio::codec::{STEREO_FRAME_SAMPLES, ShareAudioDecoder};
use crate::media::fake::StereoBeep;

/// Loudest sample of the next frames handed over, the first ones left out: the
/// codec takes a moment to follow a change.
fn loudest(rig: &mut Rig) -> f32 {
    rig.collect();
    let from = rig.heard.len() + 5;
    until("sound frames", || {
        rig.collect();
        rig.heard.len() >= from + 15
    });
    let mut decoder = ShareAudioDecoder::new().unwrap();
    let mut loudest = 0.0f32;
    for (rank, packet) in rig.heard[from..].iter().enumerate() {
        let mut frame = [0.0; STEREO_FRAME_SAMPLES];
        decoder.decode(packet, &mut frame).unwrap();
        if rank >= 5 {
            loudest = frame.iter().fold(loudest, |most, one| most.max(one.abs()));
        }
    }
    loudest
}

/// The switch of the engine turns the sound of a share into silence and back:
/// the frames go on, numbered without a gap in time, so the viewers keep the
/// same track; and it holds for the source shared next.
#[tokio::test]
async fn silence_takes_the_place_of_the_sound() {
    let (notebook, window) = (Arc::new(Notebook::default()), Hand::new(1));
    let beep = || Some(Box::new(StereoBeep::default()) as _);
    let mut prepared = prepare(&notebook, &window, beep()).await.unwrap();
    let switch = SoundSwitch::default();
    prepared.heard_through(&switch);
    window.push(1);
    let mut rig = Rig::share(prepared, &[FULL], Duration::ZERO);
    assert!(loudest(&mut rig) > 0.05, "the witness is heard");
    switch.set(SharedSound::Silence);
    assert!(loudest(&mut rig) < 0.001);

    let next = Hand::new(2);
    let prepared = prepare(&notebook, &next, beep()).await.unwrap();
    next.push(1);
    rig.sender.replace(prepared).unwrap();
    assert!(loudest(&mut rig) < 0.001, "the next source too");
    switch.set(SharedSound::Captured);
    assert!(loudest(&mut rig) > 0.05);
    assert!(rig.sounds.is_sorted_by(|a, b| a < b));
}
