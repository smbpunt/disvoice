//! Place of a member's card (F306): near the click, whole inside the
//! window. A pure function of the click, of the window's size and of the
//! card's size; the interface draws the card where it says.

use crate::app::intent::CardAnchor;

/// Width of the card, in points, when the window allows it.
pub(crate) const CARD_WIDTH: u32 = 320;
/// Height the card never exceeds, in points; its content scrolls beyond.
pub(crate) const CARD_MAX_HEIGHT: u32 = 560;
/// Space kept between the card and the window's edges.
pub(crate) const CARD_MARGIN: u32 = 8;

/// Vertical edge of the card fixed at a height of the window, in points
/// from its top: the card hangs from it or stands on it, whatever its
/// height, without leaving the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardEdge {
    /// Its top edge, at this height: the card opens downwards.
    Top(u32),
    /// Its bottom edge, at this height: the card opens upwards.
    Bottom(u32),
}

/// Where the card is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardPlacement {
    /// Left edge, in points from the window's left edge.
    pub left: u32,
    /// Fixed vertical edge.
    pub edge: CardEdge,
    /// Width of the card.
    pub width: u32,
    /// Height the card may take at most, from its fixed edge.
    pub max_height: u32,
}

/// Place of a card asked at `anchor`: right of the click, or left of it
/// when the right side is too narrow; below the click, or above it when
/// there is not room below; otherwise pushed back inside the window. A
/// window smaller than the card gives it the window minus the margins.
pub(crate) fn place(anchor: CardAnchor) -> CardPlacement {
    let (x, y) = (anchor.x, anchor.y);
    let (window_width, window_height) = (anchor.width, anchor.height);
    let width = CARD_WIDTH.min(window_width.saturating_sub(2 * CARD_MARGIN));
    let max_height = CARD_MAX_HEIGHT.min(window_height.saturating_sub(2 * CARD_MARGIN));
    let rightmost = window_width
        .saturating_sub(CARD_MARGIN + width)
        .max(CARD_MARGIN);
    let left = if x + width + CARD_MARGIN <= window_width {
        x.max(CARD_MARGIN)
    } else if x >= width + CARD_MARGIN {
        x - width
    } else {
        rightmost
    };
    let edge = if y + max_height + CARD_MARGIN <= window_height {
        CardEdge::Top(y.max(CARD_MARGIN))
    } else if y >= max_height + CARD_MARGIN {
        CardEdge::Bottom(y.min(window_height.saturating_sub(CARD_MARGIN)))
    } else {
        CardEdge::Top(
            window_height
                .saturating_sub(CARD_MARGIN + max_height)
                .max(CARD_MARGIN),
        )
    };
    CardPlacement {
        left: left.min(rightmost),
        edge,
        width,
        max_height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 1440;
    const H: u32 = 900;

    /// Top and bottom of the card drawn at its largest.
    fn span(placed: CardPlacement) -> (u32, u32) {
        match placed.edge {
            CardEdge::Top(top) => (top, top + placed.max_height),
            CardEdge::Bottom(bottom) => (bottom - placed.max_height, bottom),
        }
    }

    /// The card, at its largest, stays inside the window and its margins.
    fn assert_inside(placed: CardPlacement, width: u32, height: u32) {
        let (top, bottom) = span(placed);
        assert!(placed.left >= CARD_MARGIN, "{placed:?}");
        assert!(
            placed.left + placed.width + CARD_MARGIN <= width,
            "{placed:?}"
        );
        assert!(top >= CARD_MARGIN, "{placed:?}");
        assert!(bottom + CARD_MARGIN <= height, "{placed:?}");
    }

    /// F306: a click in the middle opens the card right of it and below.
    #[test]
    fn a_card_opens_right_of_and_below_the_click() {
        let placed = place(CardAnchor::new(400, 300, W, H));
        assert_eq!(placed.left, 400);
        assert_eq!(placed.edge, CardEdge::Top(300));
        assert_eq!(
            (placed.width, placed.max_height),
            (CARD_WIDTH, CARD_MAX_HEIGHT)
        );
    }

    /// F306: near each edge and each corner, the card turns to the other
    /// side of the click or is pushed back, whole inside the window.
    #[test]
    fn a_card_near_an_edge_or_a_corner_stays_inside() {
        let clicks = [
            (0, 450, "left edge"),
            (W, 450, "right edge"),
            (720, 0, "top edge"),
            (720, H, "bottom edge"),
            (0, 0, "top left corner"),
            (W, 0, "top right corner"),
            (0, H, "bottom left corner"),
            (W, H, "bottom right corner"),
            (5_000, 2_000, "beyond the window"),
        ];
        for (x, y, place_name) in clicks {
            let placed = place(CardAnchor::new(x, y, W, H));
            assert_inside(placed, W, H);
            let (top, bottom) = span(placed);
            let (x, y) = (x.min(W), y.min(H));
            // Near the click: it touches the card's column and row, or the
            // card is pushed against the window's margin on that side.
            let near_x = (placed.left..=placed.left + placed.width).contains(&x)
                || placed.left == CARD_MARGIN
                || placed.left + placed.width + CARD_MARGIN == W;
            let near_y =
                (top..=bottom).contains(&y) || top == CARD_MARGIN || bottom + CARD_MARGIN == H;
            assert!(near_x && near_y, "{place_name}: {placed:?}");
        }
        // Right edge: the card ends at the click; bottom edge: it stands
        // on the click.
        let right = place(CardAnchor::new(1400, 100, W, H));
        assert_eq!(right.left, 1400 - CARD_WIDTH);
        let low = place(CardAnchor::new(100, 880, W, H));
        assert_eq!(low.edge, CardEdge::Bottom(880));
    }

    /// F306: a click halfway in a window too short for the card below or
    /// above pushes it back inside.
    #[test]
    fn a_card_without_room_on_either_side_is_pushed_inside() {
        let placed = place(CardAnchor::new(100, 350, W, 700));
        assert_eq!(
            placed.edge,
            CardEdge::Top(700 - CARD_MARGIN - CARD_MAX_HEIGHT)
        );
        assert_inside(placed, W, 700);
    }

    /// F306: a window smaller than the card gives it the window minus
    /// the margins, whatever the click.
    #[test]
    fn a_window_smaller_than_the_card_holds_it_whole() {
        for (x, y) in [(0, 0), (150, 100), (300, 200)] {
            let placed = place(CardAnchor::new(x, y, 300, 200));
            assert_eq!(placed.width, 300 - 2 * CARD_MARGIN);
            assert_eq!(placed.max_height, 200 - 2 * CARD_MARGIN);
            assert_eq!(placed.left, CARD_MARGIN);
            assert_eq!(span(placed), (CARD_MARGIN, 200 - CARD_MARGIN));
            assert_inside(placed, 300, 200);
        }
        // Even an empty window does not overflow.
        let empty = place(CardAnchor::new(0, 0, 0, 0));
        assert_eq!((empty.width, empty.max_height), (0, 0));
    }
}
