//! The call view of someone who watches the video (F532, F535), pure geometry:
//! the small row of the participants with their webcams, the player, then the
//! shares beside it. The row makes way when the player would otherwise be too
//! small; without room for the player at all, everything else is laid as if
//! there were none, and the client says to make the window larger.

use super::layout::{Neighbours, PlayerLayout, player_layout};
use crate::app::TileRect;

/// The room of the call view and what is laid in it, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageRoom {
    /// Width and height, without the header, the banner and the buttons of the
    /// player.
    pub size: (f32, f32),
    /// Height of the row of the participants.
    pub row: f32,
    /// Room between two things.
    pub gap: f32,
}

/// Is the row of the participants drawn?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StageRow {
    /// At the top, over the whole width.
    Drawn,
    /// Left out: the player needs its room. The participants stay in the list
    /// of the channels.
    LeftOut,
}

/// Where everything goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageLayout {
    /// The row of the participants.
    pub row: StageRow,
    /// The player; `None`: less than 200 × 200 points, it does not play.
    pub player: Option<TileRect>,
    /// Room of the shares, never under the player; `None` if there
    /// are none, or no room for them.
    pub others: Option<TileRect>,
}

/// Lays the call view of someone who watches.
pub fn stage_layout(room: StageRoom, neighbours: Neighbours) -> StageLayout {
    let (width, height) = room.size;
    let under_row = (room.row + room.gap).min(height);
    let below = |top: f32| (width, height - top);
    let player = |row, top| {
        let laid = player_layout(below(top), neighbours, room.gap)?;
        Some(placed(row, top, laid))
    };
    player(StageRow::Drawn, under_row)
        .or_else(|| player(StageRow::LeftOut, 0.0))
        .unwrap_or_else(|| StageLayout {
            row: StageRow::Drawn,
            player: None,
            others: (neighbours == Neighbours::Videos).then_some(TileRect {
                left: 0.0,
                top: under_row,
                width,
                height: height - under_row,
            }),
        })
}

/// A layout of the room under `top`, in the whole room.
fn placed(row: StageRow, top: f32, laid: PlayerLayout) -> StageLayout {
    let lower = |one: TileRect| TileRect {
        top: one.top + top,
        ..one
    };
    StageLayout {
        row,
        player: Some(lower(laid.player)),
        others: laid.others.map(lower),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAP: f32 = 12.0;
    const ROW: f32 = 74.0;

    fn stage(size: (f32, f32), neighbours: Neighbours) -> StageLayout {
        let room = StageRoom {
            size,
            row: ROW,
            gap: GAP,
        };
        stage_layout(room, neighbours)
    }

    /// F532: whatever the window, the player is in its room, 200 × 200 at
    /// least, and neither the row nor the shares are under it.
    #[test]
    fn nothing_is_laid_under_the_player() {
        for width in (0..=1600).step_by(40) {
            for height in (0..=1200).step_by(20) {
                let size = (width as f32, height as f32);
                for neighbours in [Neighbours::None, Neighbours::Videos] {
                    let laid = stage(size, neighbours);
                    let fits = size.0 >= 200.0 && size.1 >= 200.0;
                    assert_eq!(laid.player.is_some(), fits, "{size:?}");
                    let Some(player) = laid.player else { continue };
                    let (right, bottom) = (player.left + player.width, player.top + player.height);
                    assert!(player.width >= 200.0 && player.height >= 200.0, "{size:?}");
                    assert!(player.left >= 0.0 && right <= size.0 + 0.01, "{laid:?}");
                    assert!(bottom <= size.1 + 0.01, "{size:?} {laid:?}");
                    if laid.row == StageRow::Drawn {
                        assert!(player.top >= ROW, "{size:?} {laid:?}");
                    }
                    if let Some(others) = laid.others {
                        let apart = others.left >= right || others.top >= bottom;
                        assert!(apart, "{size:?} {laid:?}");
                    }
                }
            }
        }
    }

    /// In a small window, the banner and the buttons leave less than 200 points
    /// under the row: it makes way, and comes back with a taller window.
    #[test]
    fn the_row_makes_way_in_a_small_window() {
        let smallest = stage((316.0, 252.0), Neighbours::None);
        assert_eq!(smallest.row, StageRow::LeftOut);
        assert_eq!(smallest.player.unwrap().height, 200.0);
        let taller = stage((316.0, 290.0), Neighbours::None);
        assert_eq!(taller.row, StageRow::Drawn);
        assert_eq!(taller.player.unwrap().height, 200.0);
    }

    /// F532: no room at all, no player; the shares keep theirs.
    #[test]
    fn without_room_the_others_are_laid_alone() {
        let laid = stage((316.0, 190.0), Neighbours::Videos);
        assert_eq!((laid.row, laid.player), (StageRow::Drawn, None));
        let others = laid.others.unwrap();
        assert_eq!((others.top, others.height), (ROW + GAP, 190.0 - ROW - GAP));
        assert_eq!(stage((316.0, 190.0), Neighbours::None).others, None);
    }
}
