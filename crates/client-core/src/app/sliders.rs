//! Settings sliders: continuous bar where one clicks or drags (R6),
//! value bounded and rounded to the step, place on the travel (in thousandths)
//! and texts. Pure logic.
//!
//! The value under a point of the bar ([`value_at`]) and the place of the
//! handle ([`permille_of`]) come from here: the interface does no
//! calculation of its own.

use super::intent::{SharedSlider, Slider, Step, TrackPoint};
use super::playback::ListenVolume;
use super::voice_volume::VoiceVolume;
use crate::audio::{CueVolume, Level, MicGain, UserVolume, VoiceThreshold};
use crate::i18n::{Lang, percent};

/// Full travel of a slider, in thousandths.
pub(crate) const FULL: u16 = 1000;

/// Bounds and step of a slider.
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
        Slider::UserVolume(_) | Slider::ShareVolume(_) => Range {
            min: 0.0,
            max: f32::from(UserVolume::MAX_PERCENT),
            step: 10.0,
        },
        Slider::CueVolume => Range {
            min: 0.0,
            max: f32::from(CueVolume::MAX_PERCENT),
            step: 10.0,
        },
        Slider::PlaybackVolume => Range {
            min: 0.0,
            max: f32::from(ListenVolume::MAX_PERCENT),
            step: 5.0,
        },
        Slider::Shared(SharedSlider::Volume(..)) => Range {
            min: 0.0,
            max: 100.0,
            step: 5.0,
        },
        // Share of the item, in percent: at most 43 s apart in the longest.
        Slider::Shared(SharedSlider::Position(..)) => Range {
            min: 0.0,
            max: 100.0,
            step: 0.1,
        },
        Slider::VoiceVolume => Range {
            min: 0.0,
            max: f32::from(VoiceVolume::MAX_PERCENT),
            step: 10.0,
        },
    }
}

/// Value under a point of the bar (R6): the place of the point on the bar
/// (bounded to its edges) gives a value between the bounds, rounded to the step
/// of the slider.
pub(crate) fn value_at(slider: Slider, point: TrackPoint) -> f32 {
    let range = range(slider);
    snap(
        range,
        range.min + point.fraction() * (range.max - range.min),
    )
}

/// Value one step further, within the bounds (F528).
pub(crate) fn stepped(slider: Slider, value: f32, step: Step) -> f32 {
    let range = range(slider);
    let value = match step {
        Step::Down => value - range.step,
        Step::Up => value + range.step,
    };
    snap(range, value)
}

/// Place of a value on the travel, in thousandths.
pub(crate) fn permille_of(slider: Slider, value: f32) -> u16 {
    let range = range(slider);
    let fraction = ((value - range.min) / (range.max - range.min)).clamp(0.0, 1.0);
    // Rounding of a fraction in [0, 1]: fits in a u16.
    (fraction * f32::from(FULL)).round() as u16
}

/// Microphone level on the same scale as the threshold (F20).
pub(crate) fn level_permille(level: Level) -> u16 {
    permille_of(Slider::Threshold, level.dbfs())
}

/// Text of a slider's value, in the interface language: the
/// units do not change, the percentage follows the language ("150 %",
/// "150%", F188).
pub(crate) fn text_in(slider: Slider, value: f32, lang: Lang) -> String {
    match slider {
        Slider::Threshold => format!("{value:.0} dBFS"),
        Slider::Gain => format!("{value:+.0} dB"),
        Slider::UserVolume(_)
        | Slider::CueVolume
        | Slider::ShareVolume(_)
        | Slider::PlaybackVolume
        | Slider::Shared(_)
        | Slider::VoiceVolume => percent(lang, value),
    }
}

/// The same value in French, as the module's tests check it.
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

    /// Point at `permille` thousandths of a 1000-point bar.
    fn at(permille: i32) -> TrackPoint {
        TrackPoint::new(permille, 1000).unwrap()
    }

    /// R6: the edges of the bar give the bounds, its middle the middle
    /// value.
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
        let share = Slider::ShareVolume(disvoice_protocol::UserId::new(1).unwrap());
        assert_eq!(value_at(share, at(500)), 100.0);
    }

    /// R6: beyond an edge, the bound on that side.
    #[test]
    fn outside_the_bar_is_the_nearest_bound() {
        assert_eq!(value_at(Slider::VoiceVolume, at(-40)), 0.0);
        assert_eq!(value_at(Slider::VoiceVolume, at(i32::MIN)), 0.0);
        assert_eq!(value_at(Slider::VoiceVolume, at(1300)), 100.0);
        assert_eq!(value_at(Slider::Gain, at(i32::MAX)), 20.0);
        assert_eq!(TrackPoint::new(10, 0), None);
    }

    /// R6: the value is rounded to the nearest step.
    #[test]
    fn values_snap_to_the_step() {
        // 10% per step: 44% → 40%, 46% → 50%.
        assert_eq!(value_at(Slider::VoiceVolume, at(440)), 40.0);
        assert_eq!(value_at(Slider::VoiceVolume, at(460)), 50.0);
        // 1 dB per step over 40 dB: 512/1000 → +0.48 → 0 dB; 530 → +1 dB.
        assert_eq!(value_at(Slider::Gain, at(512)), 0.0);
        assert_eq!(value_at(Slider::Gain, at(530)), 1.0);
        // Barre de 200 points, 33 points : 16,5 % → 20 %.
        let point = TrackPoint::new(33, 200).unwrap();
        assert_eq!(value_at(Slider::CueVolume, point), 20.0);
    }

    /// Each value placed returns to the same point of the bar: the handle
    /// follows the click.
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

    /// F188: percentages follow the language, decibels do not.
    #[test]
    fn values_follow_the_language() {
        let user = Slider::UserVolume(disvoice_protocol::UserId::new(1).unwrap());
        assert_eq!(text_in(user, 150.0, Lang::En), "150%");
        let share = Slider::ShareVolume(disvoice_protocol::UserId::new(1).unwrap());
        assert_eq!(text_in(share, 50.0, Lang::En), "50%");
        assert_eq!(text_in(Slider::Gain, 3.0, Lang::En), "+3 dB");
        assert_eq!(text_in(Slider::Threshold, -35.0, Lang::En), "-35 dBFS");
    }

    #[test]
    fn level_shares_the_threshold_scale() {
        assert_eq!(level_permille(Level::SILENCE), 0);
    }
}
