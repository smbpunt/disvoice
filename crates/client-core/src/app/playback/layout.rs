//! Place of the player in the call view (F532, F535), pure geometry: YouTube
//! wants 200 × 200 points at least, and nothing over it. In the smallest
//! window (860 × 600), a screen-shaped player would be under that height: the
//! compact layout keeps the least height instead of the shape.

use crate::app::TileRect;

/// Least width and height of a player, in points.
pub(super) const LEAST: f32 = 200.0;

/// Shape of the pictures.
const SCREEN: f32 = 16.0 / 9.0;

/// Part of the room left to the shares and webcams.
const OTHERS_PART: f32 = 1.0 / 3.0;

/// Least height worth giving them in the compact layout.
const OTHERS_LEAST: f32 = 60.0;

/// Is there something to show beside the player?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Neighbours {
    /// Nothing: the player has all the room.
    None,
    /// Shares or webcams.
    Videos,
}

/// How the player is laid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PlayerShape {
    /// Shaped like a screen.
    Screen,
    /// At its least height, taller than its picture: the room is short.
    Compact,
}

/// Where the player goes, and what is left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlayerLayout {
    /// The player.
    pub(crate) player: TileRect,
    /// Its shape.
    pub(crate) shape: PlayerShape,
    /// Room of the neighbours, never under the player; `None` if there are
    /// none, or no room for them.
    pub(crate) others: Option<TileRect>,
}

/// Places the player in a room of `room` (width, height) points, already
/// without the row of the participants and the banner. `None` if it cannot be
/// 200 × 200: it then does not play (F532).
pub(crate) fn player_layout(
    room: (f32, f32),
    neighbours: Neighbours,
    gap: f32,
) -> Option<PlayerLayout> {
    let room = rect(0.0, 0.0, room.0, room.1);
    let whole = || seated(room).map(|(player, shape)| laid(player, shape, None));
    match neighbours {
        Neighbours::None => whole(),
        Neighbours::Videos => {
            let parts = [beside(room, gap), under(room, gap)];
            let parts = parts.into_iter().filter_map(|(mine, others)| {
                let (player, shape) = seated(mine)?;
                (shape == PlayerShape::Screen).then(|| laid(player, shape, Some(others)))
            });
            let best = parts.max_by(|one, other| one.player.width.total_cmp(&other.player.width));
            best.or_else(|| compact(room, gap)).or_else(whole)
        }
    }
}

/// Shaped like a screen in the middle of `part`, or compact.
fn seated(part: TileRect) -> Option<(TileRect, PlayerShape)> {
    if part.width < LEAST || part.height < LEAST {
        return None;
    }
    let width = part.width.min(part.height * SCREEN);
    let (height, shape) = if width / SCREEN >= LEAST {
        (width / SCREEN, PlayerShape::Screen)
    } else {
        (LEAST, PlayerShape::Compact)
    };
    let left = part.left + (part.width - width) / 2.0;
    let top = part.top + (part.height - height) / 2.0;
    Some((rect(left, top, width, height), shape))
}

/// The least height at the top, the neighbours in what is left.
fn compact(room: TileRect, gap: f32) -> Option<PlayerLayout> {
    let (player, shape) = seated(rect(room.left, room.top, room.width, LEAST))?;
    let top = LEAST + gap;
    let others = rect(room.left, top, room.width, room.height - top);
    let worth = others.height >= OTHERS_LEAST;
    worth.then(|| laid(player, shape, Some(others)))
}

/// Neighbours at the right.
fn beside(room: TileRect, gap: f32) -> (TileRect, TileRect) {
    let others = (room.width - gap).max(0.0) * OTHERS_PART;
    let mine = (room.width - gap - others).max(0.0);
    (
        rect(room.left, room.top, mine, room.height),
        rect(room.left + mine + gap, room.top, others, room.height),
    )
}

/// Neighbours at the bottom.
fn under(room: TileRect, gap: f32) -> (TileRect, TileRect) {
    let others = (room.height - gap).max(0.0) * OTHERS_PART;
    let mine = (room.height - gap - others).max(0.0);
    (
        rect(room.left, room.top, room.width, mine),
        rect(room.left, room.top + mine + gap, room.width, others),
    )
}

fn laid(player: TileRect, shape: PlayerShape, others: Option<TileRect>) -> PlayerLayout {
    PlayerLayout {
        player,
        shape,
        others,
    }
}

fn rect(left: f32, top: f32, width: f32, height: f32) -> TileRect {
    TileRect {
        left,
        top,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAP: f32 = 12.0;

    /// Center of a window of 860 × 600: 860 less the two columns of 248 and
    /// their margins of 24; 600 less the header, the row and the call bar.
    const SMALLEST: (f32, f32) = (316.0, 330.0);

    fn inside(room: (f32, f32), one: TileRect) -> bool {
        let slack = 0.01;
        one.left >= -slack
            && one.top >= -slack
            && one.left + one.width <= room.0 + slack
            && one.top + one.height <= room.1 + slack
    }

    fn apart(one: TileRect, other: TileRect) -> bool {
        one.left + one.width <= other.left
            || other.left + other.width <= one.left
            || one.top + one.height <= other.top
            || other.top + other.height <= one.top
    }

    /// F532: at least 200 × 200 in every room, or no player; nothing over it.
    #[test]
    fn a_player_is_never_too_small_nor_covered() {
        for width in (0..=1600).step_by(20) {
            for height in (0..=1200).step_by(20) {
                let room = (width as f32, height as f32);
                for neighbours in [Neighbours::None, Neighbours::Videos] {
                    let laid = player_layout(room, neighbours, GAP);
                    let fits = room.0 >= LEAST && room.1 >= LEAST;
                    assert_eq!(laid.is_some(), fits, "{room:?} {neighbours:?}");
                    let Some(laid) = laid else { continue };
                    let player = laid.player;
                    assert!(player.width >= LEAST && player.height >= LEAST, "{room:?}");
                    assert!(inside(room, player), "{room:?} {player:?}");
                    if let Some(others) = laid.others {
                        assert!(inside(room, others), "{room:?} {others:?}");
                        assert!(apart(player, others), "{room:?} {laid:?}");
                    }
                }
            }
        }
    }

    /// At 860 × 600, shaped like a screen it would be 316 × 178.
    #[test]
    fn the_smallest_window_gets_the_compact_player() {
        let alone = player_layout(SMALLEST, Neighbours::None, GAP).unwrap();
        assert_eq!(alone.shape, PlayerShape::Compact);
        assert_eq!((alone.player.width, alone.player.height), (316.0, 200.0));
        assert_eq!(alone.others, None);

        let beside = player_layout(SMALLEST, Neighbours::Videos, GAP).unwrap();
        assert_eq!(beside.shape, PlayerShape::Compact);
        assert_eq!((beside.player.width, beside.player.height), (316.0, 200.0));
        assert_eq!(beside.others.unwrap().height, 118.0);
        // Even shorter, the player goes before the shares.
        let short = player_layout((316.0, 240.0), Neighbours::Videos, GAP).unwrap();
        assert_eq!(short.player.height, 200.0);
        assert_eq!(short.others, None);
    }

    #[test]
    fn a_wide_window_gets_a_screen_and_its_neighbours() {
        let alone = player_layout((1280.0, 900.0), Neighbours::None, GAP).unwrap();
        assert_eq!(alone.shape, PlayerShape::Screen);
        assert_eq!((alone.player.width, alone.player.height), (1280.0, 720.0));
        let shared = player_layout((1600.0, 700.0), Neighbours::Videos, GAP).unwrap();
        assert_eq!(shared.shape, PlayerShape::Screen);
        // Beside rather than under: the picture is the largest there.
        assert!(shared.others.unwrap().left >= shared.player.left + shared.player.width);
    }
}
