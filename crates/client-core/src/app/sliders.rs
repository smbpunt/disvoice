//! Curseurs des réglages : correspondance entre la course affichée (en
//! millièmes) et la valeur bornée du réglage, pas et textes. Logique pure.

use super::intent::{Slider, Step};
use crate::audio::{CueVolume, Level, MicGain, UserVolume, VoiceThreshold};

/// Course complète d'un curseur, en millièmes.
pub(crate) const FULL: u16 = 1000;

/// Bornes et pas d'un curseur.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Range {
    min: f32,
    max: f32,
    step: f32,
}

fn range(slider: Slider) -> Range {
    match slider {
        Slider::Threshold => Range {
            min: VoiceThreshold::MIN_DBFS,
            max: VoiceThreshold::MAX_DBFS,
            step: 1.0,
        },
        Slider::Gain => Range {
            min: MicGain::MIN_DB,
            max: MicGain::MAX_DB,
            step: 1.0,
        },
        Slider::UserVolume(_) | Slider::ShareVolume => Range {
            min: 0.0,
            max: f32::from(UserVolume::MAX_PERCENT),
            step: 10.0,
        },
        Slider::CueVolume => Range {
            min: 0.0,
            max: f32::from(CueVolume::MAX_PERCENT),
            step: 10.0,
        },
    }
}

/// Valeur au point `permille` de la course, arrondie au pas.
pub(crate) fn value_at(slider: Slider, permille: u16) -> f32 {
    let range = range(slider);
    let fraction = f32::from(permille.min(FULL)) / f32::from(FULL);
    let raw = range.min + (range.max - range.min) * fraction;
    snap(range, raw)
}

/// Valeur avancée d'un pas, dans les bornes.
pub(crate) fn nudged(slider: Slider, value: f32, step: Step) -> f32 {
    let range = range(slider);
    let delta = match step {
        Step::Down => -range.step,
        Step::Up => range.step,
    };
    snap(range, value + delta)
}

/// Place d'une valeur sur la course, en millièmes.
pub(crate) fn permille_of(slider: Slider, value: f32) -> u16 {
    let range = range(slider);
    let fraction = ((value - range.min) / (range.max - range.min)).clamp(0.0, 1.0);
    // Arrondi d'une fraction dans [0, 1] : tient dans un u16.
    (fraction * f32::from(FULL)).round() as u16
}

/// Niveau du micro sur la même échelle que le seuil (F20).
pub(crate) fn level_permille(level: Level) -> u16 {
    permille_of(Slider::Threshold, level.dbfs())
}

/// Texte de la valeur d'un curseur.
pub(crate) fn text(slider: Slider, value: f32) -> String {
    match slider {
        Slider::Threshold => format!("{value:.0} dBFS"),
        Slider::Gain => format!("{value:+.0} dB"),
        Slider::UserVolume(_) | Slider::CueVolume | Slider::ShareVolume => {
            format!("{value:.0} %")
        }
    }
}

fn snap(range: Range, value: f32) -> f32 {
    ((value / range.step).round() * range.step).clamp(range.min, range.max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn course_maps_to_bounded_values() {
        assert_eq!(value_at(Slider::Threshold, 0), -70.0);
        assert_eq!(value_at(Slider::Threshold, 1000), 0.0);
        assert_eq!(value_at(Slider::Threshold, 2000), 0.0);
        assert_eq!(value_at(Slider::Gain, 500), 0.0);
        let user = Slider::UserVolume(disvoice_protocol::UserId::new(1).unwrap());
        assert_eq!(value_at(user, 333), 70.0);
        assert_eq!(permille_of(Slider::Gain, 20.0), 1000);
        assert_eq!(permille_of(Slider::Threshold, -35.0), 500);
        assert_eq!(value_at(Slider::CueVolume, 1000), 100.0);
        assert_eq!(value_at(Slider::CueVolume, 333), 30.0);
    }

    #[test]
    fn steps_stay_in_bounds() {
        assert_eq!(nudged(Slider::Gain, 20.0, Step::Up), 20.0);
        assert_eq!(nudged(Slider::Gain, 0.0, Step::Down), -1.0);
        let user = Slider::UserVolume(disvoice_protocol::UserId::new(1).unwrap());
        assert_eq!(nudged(user, 0.0, Step::Down), 0.0);
        assert_eq!(text(Slider::Gain, 3.0), "+3 dB");
        assert_eq!(text(user, 150.0), "150 %");
    }

    #[test]
    fn level_shares_the_threshold_scale() {
        assert_eq!(level_permille(Level::SILENCE), 0);
    }
}
