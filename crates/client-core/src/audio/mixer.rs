//! Mixage des locuteurs : chaque voix est pondérée par son volume (F24),
//! puis la somme passe par un limiteur doux qui évite la saturation.

use super::settings::UserVolume;

/// En dessous de ce niveau, le limiteur ne touche pas au signal.
const KNEE: f32 = 0.8;

/// Ajoute une voix au mixage, pondérée par son volume.
pub(crate) fn add_voice(mix: &mut [f32], voice: &[f32], volume: UserVolume) {
    let factor = volume.factor();
    for (out, sample) in mix.iter_mut().zip(voice) {
        *out += sample * factor;
    }
}

/// Ramène le mixage dans [-1, 1] sans écrêtage brutal : linéaire jusqu'au
/// coude, puis compression progressive vers la pleine échelle.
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
        // Le limiteur est monotone et laisse intact ce qui est sous le coude.
        let mut ramp: Vec<f32> = (0..=300).map(|index| index as f32 / 100.0).collect();
        limit(&mut ramp);
        assert!(ramp.windows(2).all(|pair| pair[0] <= pair[1]));
        assert!(ramp[..=100].windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(ramp[50], 0.5);
        assert!(ramp[300] <= 1.0);
    }
}
