//! Buttons that keep only their icon when room is short (F263): the
//! commands of the watched share in the call view never overflow it, and
//! the room they free goes back to the title beside them. Pure rule: the
//! widths come from the interface, which measures them.

/// How a row of buttons is drawn in the width it is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonsFit {
    /// Icon and text: the labelled buttons fit.
    Labels,
    /// Icon only, the text in the tooltip.
    Icons,
}

/// Layout rounding, in pixels: a row given exactly the width it asked for
/// may get a fraction of a pixel less.
const ROUNDING: f32 = 0.5;

impl ButtonsFit {
    /// Labels when the whole row with its labelled buttons (`labelled`
    /// wide at the least, its title squeezed to nothing) still leaves
    /// `title_min` to the title in `available`; icons otherwise. An unknown
    /// width (not a number) gives icons, which never overflow.
    pub fn for_width(available: f32, labelled: f32, title_min: f32) -> Self {
        if available + ROUNDING >= labelled + title_min {
            Self::Labels
        } else {
            Self::Icons
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of 420 px at the least with its labels, 100 left to the title:
    /// the labels stay from 520 − 0.5 = 519.5.
    const LABELLED: f32 = 420.;
    const TITLE: f32 = 100.;

    #[test]
    fn labels_are_kept_when_they_fit_beside_the_title() {
        assert_eq!(
            ButtonsFit::for_width(900., LABELLED, TITLE),
            ButtonsFit::Labels
        );
        assert_eq!(
            ButtonsFit::for_width(520., LABELLED, TITLE),
            ButtonsFit::Labels
        );
    }

    /// The threshold itself, half a pixel under the sum, then a quarter of
    /// a pixel under it: a change of the tolerance fails one of the two.
    #[test]
    fn the_threshold_is_half_a_pixel_under_the_sum() {
        assert_eq!(
            ButtonsFit::for_width(519.5, LABELLED, TITLE),
            ButtonsFit::Labels
        );
        assert_eq!(
            ButtonsFit::for_width(519.25, LABELLED, TITLE),
            ButtonsFit::Icons
        );
    }

    /// The buttons alone would fit, but not with the title's room.
    #[test]
    fn the_title_keeps_its_room() {
        assert_eq!(
            ButtonsFit::for_width(450., LABELLED, TITLE),
            ButtonsFit::Icons
        );
        assert_eq!(
            ButtonsFit::for_width(0., LABELLED, TITLE),
            ButtonsFit::Icons
        );
    }

    #[test]
    fn an_unknown_width_gives_icons() {
        assert_eq!(
            ButtonsFit::for_width(f32::NAN, LABELLED, TITLE),
            ButtonsFit::Icons
        );
        assert_eq!(
            ButtonsFit::for_width(900., f32::NAN, TITLE),
            ButtonsFit::Icons
        );
    }
}
