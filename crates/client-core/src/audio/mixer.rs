//! Speaker mixing: each voice is weighted by its volume (F24),
//! then the sum goes through a soft limiter that avoids saturation. The sound
//! of a share (stereo, F123) is added to the voice copied onto both
//! channels, at the gain of its lane.

use super::FRAME_SAMPLES;
use super::codec::STEREO_FRAME_SAMPLES;
use super::settings::UserVolume;

/// Below this level, the limiter does not touch the signal.
const KNEE: f32 = 0.8;

/// Adds a voice to the mix, weighted by its volume.
pub(crate) fn add_voice(mix: &mut [f32], voice: &[f32], volume: UserVolume) {
    let factor = volume.factor();
    for (out, sample) in mix.iter_mut().zip(voice) {
        *out += sample * factor;
    }
}

/// Copies a mono frame to the left and right of an interleaved frame.
pub(crate) fn spread(mono: &[f32; FRAME_SAMPLES], stereo: &mut [f32; STEREO_FRAME_SAMPLES]) {
    for (pair, sample) in stereo.as_chunks_mut::<2>().0.iter_mut().zip(mono) {
        pair.fill(*sample);
    }
}

/// Adds the sound of a share (interleaved stereo) to the mix. Its gain goes
/// straight from `from`, the one of the frame before, to `to`: no step, hence
/// no click, when its volume changes or when it is cut.
pub(crate) fn add_share(
    mix: &mut [f32; STEREO_FRAME_SAMPLES],
    share: &[f32; STEREO_FRAME_SAMPLES],
    from: f32,
    to: f32,
) {
    let step = (to - from) / FRAME_SAMPLES as f32;
    let pairs = mix.as_chunks_mut::<2>().0.iter_mut();
    for (index, (out, pair)) in pairs.zip(share.as_chunks::<2>().0).enumerate() {
        let gain = from + step * (index + 1) as f32;
        out[0] += pair[0] * gain;
        out[1] += pair[1] * gain;
    }
}

/// Brings the mix back into [-1, 1] without brutal clipping: linear up to the
/// knee, then progressive compression towards full scale.
pub(crate) fn limit(mix: &mut [f32]) {
    let headroom = 1.0 - KNEE;
    for sample in mix.iter_mut() {
        let magnitude = sample.abs();
        if magnitude > KNEE {
            let compressed = KNEE + headroom * ((magnitude - KNEE) / headroom).tanh();
            *sample = compressed.copysign(*sample);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::{rms, sine};

    fn volume(percent: u16) -> UserVolume {
        UserVolume::from_percent(percent).unwrap()
    }

    #[test]
    fn each_voice_follows_its_own_volume() {
        let voice = sine(300.0, 0.2, 960);
        for (percent, expected) in [(0, 0.0), (50, 0.5), (100, 1.0), (200, 2.0)] {
            let mut mix = vec![0.0; 960];
            add_voice(&mut mix, &voice, volume(percent));
            limit(&mut mix);
            assert!(
                (rms(&mix) - rms(&voice) * expected).abs() < 1e-4,
                "{percent} %"
            );
        }
    }

    #[test]
    fn several_loud_speakers_do_not_saturate() {
        let mut mix = vec![0.0; 960];
        for frequency in [200.0, 330.0, 470.0] {
            add_voice(&mut mix, &sine(frequency, 0.9, 960), volume(200));
        }
        assert!(mix.iter().any(|sample| sample.abs() > 1.0));
        limit(&mut mix);
        assert!(mix.iter().all(|sample| sample.abs() <= 1.0));
        // The limiter is monotone and leaves intact what is below the knee.
        let mut ramp: Vec<f32> = (0..=300).map(|index| index as f32 / 100.0).collect();
        limit(&mut ramp);
        assert!(ramp.windows(2).all(|pair| pair[0] <= pair[1]));
        assert!(ramp[..=100].windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(ramp[50], 0.5);
        assert!(ramp[300] <= 1.0);
    }

    #[test]
    fn the_share_is_added_to_both_ears_with_its_own_volume() {
        let voice = [0.1; FRAME_SAMPLES];
        let mut share = [0.0; STEREO_FRAME_SAMPLES];
        for pair in share.as_chunks_mut::<2>().0 {
            pair.copy_from_slice(&[0.4, -0.2]);
        }
        let mut mix = [0.0; STEREO_FRAME_SAMPLES];
        spread(&voice, &mut mix);
        add_share(&mut mix, &share, 0.5, 0.5);
        assert!((mix[0] - 0.3).abs() < 1e-6 && (mix[1] - 0.0).abs() < 1e-6);
        spread(&voice, &mut mix);
        add_share(&mut mix, &share, 0.0, 0.0);
        assert!(mix.iter().all(|sample| (sample - 0.1).abs() < 1e-6));
    }

    /// A cut goes down to nothing within the frame, both ears together.
    #[test]
    fn a_change_of_volume_makes_no_step() {
        let share = [1.0; STEREO_FRAME_SAMPLES];
        let mut mix = [0.0; STEREO_FRAME_SAMPLES];
        add_share(&mut mix, &share, 1.0, 0.0);
        let (pairs, _) = mix.as_chunks::<2>();
        assert!(pairs.iter().all(|pair| pair[0] == pair[1]));
        assert!(pairs[0][0] > 0.99 && pairs[FRAME_SAMPLES - 1][0].abs() < 1e-6);
        for two in pairs.windows(2) {
            assert!((two[1][0] - two[0][0]).abs() < 1.1 / FRAME_SAMPLES as f32);
        }
    }
}
