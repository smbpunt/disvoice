//! Accent ring around whoever speaks (F25), doubled for a priority speaker
//! (F439): round around a photo, with straight corners around a webcam (F478).

use disvoice_client_core::app::SpeakingView;
use gpui::{Div, ParentElement as _, Pixels, Styled as _, div};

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

fn ring(speaking: SpeakingView, width: Pixels, shape: Shape, t: &Theme) -> Div {
    let (color, doubled) = match speaking {
        SpeakingView::Silent => (t.color.transparent, false),
        SpeakingView::Speaking => (t.color.accent, false),
        SpeakingView::Priority => (t.color.accent, true),
    };
    let ring = div().relative().flex_none().border(width);
    shape
        .of(ring)
        .border_color(color)
        .children(doubled.then(|| outer_ring(width, shape, t)))
}

/// Second ring, around one of thickness `width`: half of it for the gap, half
/// for the stroke. An absolute child is placed from the inside of its parent's
/// border, hence twice the thickness.
fn outer_ring(width: Pixels, shape: Shape, t: &Theme) -> Div {
    let outside = -(width * 2.);
    let ring = div()
        .absolute()
        .top(outside)
        .bottom(outside)
        .left(outside)
        .right(outside);
    shape
        .of(ring)
        .border(width / 2.)
        .border_color(t.color.accent)
}
