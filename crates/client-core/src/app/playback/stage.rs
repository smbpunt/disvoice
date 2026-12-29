//! The call view of someone who watches the video (F532, F535), pure geometry:
//! the small row of the webcams if there are some (F481), the player, then the
//! shares beside it. The row makes way when the player would otherwise be too
//! small; without room for the player at all, everything else is laid as if
//! there were none, and the client says to make the window larger. In a window
//! of its own, the player has it all: the page of YouTube centres the picture.

use super::layout::{LEAST, Neighbours, PlayerLayout, player_layout};
use crate::app::TileRect;

/// The room of the call view and what is laid in it, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageRoom {
    /// Width and height, without the header and the bar of the video.
    pub size: (f32, f32),
    /// Height of the row of the webcams; `None`: nobody in it, and neither its
    /// place nor the gap under it are kept (F481).
    pub row: Option<f32>,
    /// Room between two things.
    pub gap: f32,
    /// Shape of the player.
    pub fill: PlayerFill,
}

/// What the player does of the room it is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerFill {
    /// Shaped like a screen, in the middle: the call view.
    Screen,
    /// Takes it all: its own windows, where whatever is beside the player is
    /// the bar (F528).
    Room,
}

/// Is the row of the webcams drawn?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StageRow {
    /// At the top, over the whole width.
    Drawn,
    /// Left out: nobody in it, or the player needs its room. The participants
    /// stay in the list of the channels.
    LeftOut,
}

/// Where everything goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageLayout {
    /// The row of the webcams.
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
    let (row, under_row) = match room.row {
        Some(row) => (StageRow::Drawn, (row + room.gap).min(height)),
        None => (StageRow::LeftOut, 0.0),
    };
    let below = |top: f32| (width, height - top);
    if room.fill == PlayerFill::Room {
        return whole(room.size);
    }
    let player = |row, top| {
        let laid = player_layout(below(top), neighbours, room.gap)?;
        Some(placed(row, top, laid))
    };
    player(row, under_row)
        .or_else(|| player(StageRow::LeftOut, 0.0))
        .unwrap_or_else(|| StageLayout {
            row,
            player: None,
            others: (neighbours == Neighbours::Videos).then_some(TileRect {
                left: 0.0,
                top: under_row,
                width,
                height: height - under_row,
            }),
        })
}

/// The player alone, everywhere; none under its least size (F532).
fn whole((width, height): (f32, f32)) -> StageLayout {
    let fits = width >= LEAST && height >= LEAST;
    StageLayout {
        row: StageRow::LeftOut,
        player: fits.then_some(TileRect {
            left: 0.0,
            top: 0.0,
            width,
            height,
        }),
        others: None,
    }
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
        under(Some(ROW), size, neighbours)
    }

    fn under(row: Option<f32>, size: (f32, f32), neighbours: Neighbours) -> StageLayout {
        let room = StageRoom {
            size,
            row,
            gap: GAP,
            fill: PlayerFill::Screen,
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

    /// F481, F528: without a webcam, neither a row nor the gap under it: the
    /// player, or the shares when it has no room, start at the very top.
    #[test]
    fn without_a_webcam_there_is_no_row_nor_gap() {
        for neighbours in [Neighbours::None, Neighbours::Videos] {
            let laid = under(None, (900.0, 600.0), neighbours);
            assert_eq!(laid.row, StageRow::LeftOut);
            let alone = player_layout((900.0, 600.0), neighbours, GAP).unwrap();
            assert_eq!(laid.player, Some(alone.player));
            assert_eq!(laid.others, alone.others);
        }
        let laid = under(None, (316.0, 190.0), Neighbours::Videos);
        assert_eq!((laid.row, laid.player), (StageRow::LeftOut, None));
        let others = laid.others.unwrap();
        assert_eq!((others.top, others.height), (0.0, 190.0));
    }

    /// F528, F532: in its own window the player fills the room, whatever its
    /// shape; too small, there is none.
    #[test]
    fn in_its_window_the_player_fills_the_room() {
        for size in [(560.0, 334.0), (1920.0, 1080.0), (200.0, 900.0)] {
            let room = StageRoom {
                size,
                row: None,
                gap: 0.0,
                fill: PlayerFill::Room,
            };
            let player = stage_layout(room, Neighbours::None).player.unwrap();
            assert_eq!((player.left, player.top), (0.0, 0.0));
            assert_eq!((player.width, player.height), size);
            for size in [(199.0, size.1), (size.0, 199.0)] {
                let small = StageRoom { size, ..room };
                assert_eq!(stage_layout(small, Neighbours::None).player, None);
            }
        }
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
