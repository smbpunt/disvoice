//! Curseurs des réglages : barre continue où l'on clique ou glisse (R6),
//! valeur bornée et arrondie au pas, place sur la course (en millièmes)
//! et textes. Logique pure.
//!
//! La valeur sous un point de la barre ([`value_at`]) et la place de la
//! poignée ([`permille_of`]) viennent d'ici : l'interface ne refait aucun
//! calcul.

use super::intent::{Slider, TrackPoint};
use super::voice_volume::VoiceVolume;
use crate::audio::{CueVolume, Level, MicGain, UserVolume, VoiceThreshold};
use crate::i18n::{Lang, percent};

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
        Slider::VoiceVolume => Range {
            min: 0.0,
            max: f32::from(VoiceVolume::MAX_PERCENT),
            step: 10.0,
        },
    }
}

/// Valeur sous un point de la barre (R6) : la place du point sur la barre
/// (bornée à ses bords) donne une valeur entre les bornes, arrondie au pas
/// du curseur.
pub(crate) fn value_at(slider: Slider, point: TrackPoint) -> f32 {
    let range = range(slider);
    snap(
        range,
        range.min + point.fraction() * (range.max - range.min),
    )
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

/// Texte de la valeur d'un curseur, dans la langue de l'interface : les
/// unités ne changent pas, le pourcentage suit la langue (« 150 % »,
/// « 150% », F188).
pub(crate) fn text_in(slider: Slider, value: f32, lang: Lang) -> String {
    match slider {
        Slider::Threshold => format!("{value:.0} dBFS"),
        Slider::Gain => format!("{value:+.0} dB"),
        Slider::UserVolume(_) | Slider::CueVolume | Slider::ShareVolume | Slider::VoiceVolume => {
            percent(lang, value)
        }
    }
}

/// La même valeur en français, telle que les tests du module la vérifient.
#[cfg(test)]
fn text(slider: Slider, value: f32) -> String {
    text_in(slider, value, Lang::Fr)
}

fn snap(range: Range, value: f32) -> f32 {
    ((value / range.step).round() * range.step).clamp(range.min, range.max)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Point à `permille` millièmes d'une barre de 1000 points.
    fn at(permille: i32) -> TrackPoint {
        TrackPoint::new(permille, 1000).unwrap()
    }

    /// R6 : les bords de la barre donnent les bornes, son milieu la valeur
    /// du milieu.
    #[test]
    fn the_edges_and_the_middle() {
        assert_eq!(value_at(Slider::Threshold, at(0)), -70.0);
        assert_eq!(value_at(Slider::Threshold, at(1000)), 0.0);
        assert_eq!(value_at(Slider::Threshold, at(500)), -35.0);
        assert_eq!(value_at(Slider::Gain, at(0)), -20.0);
        assert_eq!(value_at(Slider::Gain, at(1000)), 20.0);
        assert_eq!(value_at(Slider::Gain, at(500)), 0.0);
        assert_eq!(value_at(Slider::VoiceVolume, at(500)), 50.0);
        assert_eq!(value_at(Slider::CueVolume, at(1000)), 100.0);
        let user = Slider::UserVolume(disvoice_protocol::UserId::new(1).unwrap());
        assert_eq!(value_at(user, at(1000)), 200.0);
        assert_eq!(value_at(Slider::ShareVolume, at(500)), 100.0);
    }

    /// R6 : au-delà d'un bord, la borne de ce côté.
    #[test]
    fn outside_the_bar_is_the_nearest_bound() {
        assert_eq!(value_at(Slider::VoiceVolume, at(-40)), 0.0);
        assert_eq!(value_at(Slider::VoiceVolume, at(i32::MIN)), 0.0);
        assert_eq!(value_at(Slider::VoiceVolume, at(1300)), 100.0);
        assert_eq!(value_at(Slider::Gain, at(i32::MAX)), 20.0);
        assert_eq!(TrackPoint::new(10, 0), None);
    }

    /// R6 : la valeur est arrondie au pas le plus proche.
    #[test]
    fn values_snap_to_the_step() {
        // 10 % par pas : 44 % → 40 %, 46 % → 50 %.
        assert_eq!(value_at(Slider::VoiceVolume, at(440)), 40.0);
        assert_eq!(value_at(Slider::VoiceVolume, at(460)), 50.0);
        // 1 dB par pas sur 40 dB : 512/1000 → +0,48 → 0 dB ; 530 → +1 dB.
        assert_eq!(value_at(Slider::Gain, at(512)), 0.0);
        assert_eq!(value_at(Slider::Gain, at(530)), 1.0);
        // Barre de 200 points, 33 points : 16,5 % → 20 %.
        let point = TrackPoint::new(33, 200).unwrap();
        assert_eq!(value_at(Slider::CueVolume, point), 20.0);
    }

    /// Chaque valeur placée revient au même point de la barre : la poignée
    /// suit le clic.
    #[test]
    fn the_handle_follows_the_value() {
        for (permille, value) in [(0, 0.0), (500, 50.0), (1000, 100.0)] {
            assert_eq!(value_at(Slider::VoiceVolume, at(permille)), value);
            assert_eq!(i32::from(permille_of(Slider::VoiceVolume, value)), permille);
        }
        assert_eq!(permille_of(Slider::Gain, 20.0), 1000);
        assert_eq!(permille_of(Slider::Threshold, -35.0), 500);
    }

    #[test]
    fn texts_of_values() {
        let user = Slider::UserVolume(disvoice_protocol::UserId::new(1).unwrap());
        assert_eq!(text(Slider::Gain, 3.0), "+3 dB");
        assert_eq!(text(user, 150.0), "150 %");
    }

    /// F188 : les pourcentages suivent la langue, les décibels non.
    #[test]
    fn values_follow_the_language() {
        let user = Slider::UserVolume(disvoice_protocol::UserId::new(1).unwrap());
        assert_eq!(text_in(user, 150.0, Lang::En), "150%");
        assert_eq!(text_in(Slider::ShareVolume, 50.0, Lang::En), "50%");
        assert_eq!(text_in(Slider::Gain, 3.0, Lang::En), "+3 dB");
        assert_eq!(text_in(Slider::Threshold, -35.0, Lang::En), "-35 dBFS");
    }

    #[test]
    fn level_shares_the_threshold_scale() {
        assert_eq!(level_permille(Level::SILENCE), 0);
    }
}
