//! Curseurs des réglages : cases cliquables et valeur bornée du réglage,
//! place sur la course (en millièmes), pas et textes. Logique pure.
//!
//! F155 : la valeur d'une case et l'allumage des cases viennent du même
//! calcul ([`cell_value`]) : la case cliquée devient la dernière allumée
//! et la valeur affichée est la sienne. L'interface ne refait aucun
//! arrondi.

use super::intent::{Slider, Step};
use super::voice_volume::VoiceVolume;
use crate::audio::{CueVolume, Level, MicGain, UserVolume, VoiceThreshold};
use crate::i18n::{Lang, percent};

/// Course complète d'un curseur, en millièmes.
pub(crate) const FULL: u16 = 1000;

/// Cases d'un curseur, au plus : moins s'il a moins de pas, pour que deux
/// cases n'aient jamais la même valeur.
const MAX_CELLS: u16 = 20;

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

/// Nombre de pas entre les bornes.
fn steps(range: Range) -> u16 {
    // Bornes et pas des réglages : au plus quelques centaines de pas.
    ((range.max - range.min) / range.step).round() as u16
}

/// Nombre de cases du curseur.
pub(crate) fn cells(slider: Slider) -> u16 {
    steps(range(slider)).min(MAX_CELLS)
}

/// Valeur de la case `cell` (comptée de 0), sur un pas : la dernière vaut
/// le maximum, et aucune ne vaut le minimum (aucune case allumée).
/// `None` hors du curseur.
pub(crate) fn cell_value(slider: Slider, cell: u16) -> Option<f32> {
    let range = range(slider);
    let (steps, cells) = (u32::from(steps(range)), u32::from(cells(slider)));
    if u32::from(cell) >= cells {
        return None;
    }
    // Arrondi entier au plus proche : au moins un pas d'une case à l'autre.
    let step = ((u32::from(cell) + 1) * steps * 2 + cells) / (cells * 2);
    Some(range.min + range.step * step as f32)
}

/// Nombre de cases allumées pour une valeur : celles dont la valeur ne la
/// dépasse pas.
pub(crate) fn lit_cells(slider: Slider, value: f32) -> u16 {
    let count = (0..cells(slider))
        .filter_map(|cell| cell_value(slider, cell))
        .take_while(|cell| *cell <= value)
        .count();
    // Au plus `MAX_CELLS` cases.
    u16::try_from(count).unwrap_or(MAX_CELLS)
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

    fn all() -> [Slider; 6] {
        let user = Slider::UserVolume(disvoice_protocol::UserId::new(1).unwrap());
        [
            Slider::Threshold,
            Slider::Gain,
            user,
            Slider::CueVolume,
            Slider::ShareVolume,
            Slider::VoiceVolume,
        ]
    }

    #[test]
    fn cells_map_to_bounded_values() {
        assert_eq!(cells(Slider::Threshold), 20);
        assert_eq!(cell_value(Slider::Threshold, 0), Some(-66.0));
        assert_eq!(cell_value(Slider::Threshold, 19), Some(0.0));
        assert_eq!(cell_value(Slider::Threshold, 20), None);
        assert_eq!(cell_value(Slider::Gain, 9), Some(0.0));
        assert_eq!(cell_value(Slider::ShareVolume, 9), Some(100.0));
        assert_eq!(cells(Slider::CueVolume), 10);
        assert_eq!(cell_value(Slider::CueVolume, 9), Some(100.0));
        // F182 : le volume des voix, de 0 à 100 % par pas de 10.
        assert_eq!(cells(Slider::VoiceVolume), 10);
        assert_eq!(cell_value(Slider::VoiceVolume, 4), Some(50.0));
        assert_eq!(nudged(Slider::VoiceVolume, 100.0, Step::Up), 100.0);
        assert_eq!(permille_of(Slider::Gain, 20.0), 1000);
        assert_eq!(permille_of(Slider::Threshold, -35.0), 500);
    }

    /// F155 : deux cases n'ont jamais la même valeur, et chaque case
    /// cliquée est la dernière allumée.
    #[test]
    fn every_cell_lights_up_to_itself() {
        for slider in all() {
            let range = range(slider);
            assert_eq!(lit_cells(slider, range.min), 0, "{slider:?}");
            for cell in 0..cells(slider) {
                let value = cell_value(slider, cell).unwrap();
                assert_eq!(snap(range, value), value, "{slider:?} {cell}");
                assert_eq!(lit_cells(slider, value), cell + 1, "{slider:?} {cell}");
            }
        }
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
