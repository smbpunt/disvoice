//! Ring around whoever speaks (F25), doubled and of its own color for a
//! priority speaker (F439): round around a photo, with straight corners around a webcam (F478).

use disvoice_client_core::app::SpeakingView;
use gpui::{BoxShadow, Div, Hsla, ParentElement as _, Pixels, Styled as _, div};

use crate::theme::Theme;

/// What the ring goes around.
#[derive(Clone, Copy)]
enum Shape {
    Round,
    Straight,
}

impl Shape {
    fn of(self, ring: Div) -> Div {
        match self {
            Self::Round => ring.rounded_full(),
            Self::Straight => ring,
        }
    }
}

/// Ring of thickness `width` around the avatar of whoever speaks, transparent
/// otherwise. The second one, of a priority speaker, is painted outside, so
/// nothing moves when it appears.
pub(crate) fn speaking_ring(speaking: SpeakingView, width: Pixels, avatar: Div, t: &Theme) -> Div {
    ring(speaking, width, Shape::Round, t).child(avatar)
}

/// The same around the rectangle of a webcam, whose caller sets the size:
/// `content` fills it.
pub(crate) fn speaking_frame(
    speaking: SpeakingView,
    width: Pixels,
    content: Div,
    t: &Theme,
) -> Div {
    ring(speaking, width, Shape::Straight, t).child(content.absolute().inset_0())
}

/// Halo around the large picture of whoever speaks, in the call view (F490);
/// none in a theme that has none.
pub(crate) fn speaking_halo(speaking: SpeakingView, t: &Theme) -> Vec<BoxShadow> {
    match speaking {
        SpeakingView::Silent => Vec::new(),
        SpeakingView::Speaking | SpeakingView::Priority => t.shadow.speaking.clone(),
    }
}

/// Color of the ring, and whether there is a second one.
fn look(speaking: SpeakingView, t: &Theme) -> (Hsla, bool) {
    match speaking {
        SpeakingView::Silent => (t.color.transparent, false),
        SpeakingView::Speaking => (t.color.speaking_ring, false),
        SpeakingView::Priority => (t.color.priority_ring, true),
    }
}

fn ring(speaking: SpeakingView, width: Pixels, shape: Shape, t: &Theme) -> Div {
    let (color, doubled) = look(speaking, t);
    let ring = div().relative().flex_none().border(width);
    shape
        .of(ring)
        .border_color(color)
        .children(doubled.then(|| outer_ring(width, shape, color)))
}

/// Second ring, around one of thickness `width`: half of it for the gap, half
/// for the stroke. An absolute child is placed from the inside of its parent's
/// border, hence twice the thickness.
fn outer_ring(width: Pixels, shape: Shape, color: Hsla) -> Div {
    let outside = -(width * 2.);
    let ring = div()
        .absolute()
        .top(outside)
        .bottom(outside)
        .left(outside)
        .right(outside);
    shape.of(ring).border(width / 2.).border_color(color)
}

#[cfg(test)]
mod tests {
    use disvoice_theme::BuiltIn;

    use super::*;
    use crate::theme::built_in;

    /// F439, F491: a priority speaker has their own color and a second ring;
    /// a silent one, no ring nor halo.
    #[test]
    fn each_way_to_speak_has_its_ring() {
        for name in BuiltIn::ALL {
            let t = built_in(name);
            let silent = look(SpeakingView::Silent, &t);
            assert_eq!(silent, (t.color.transparent, false), "{name:?}");
            let speaking = look(SpeakingView::Speaking, &t);
            assert_eq!(speaking, (t.color.speaking_ring, false), "{name:?}");
            let priority = look(SpeakingView::Priority, &t);
            assert_eq!(priority, (t.color.priority_ring, true), "{name:?}");
            assert!(speaking_halo(SpeakingView::Silent, &t).is_empty());
            for heard in [SpeakingView::Speaking, SpeakingView::Priority] {
                assert_eq!(speaking_halo(heard, &t), t.shadow.speaking, "{name:?}");
            }
        }
    }
}
