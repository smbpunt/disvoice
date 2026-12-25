//! What the views draw of a webcam over a share and of one shown as a share
//! is, checked on their text (the client has no rendering in tests).

use super::section;

const BUBBLE: &str = include_str!("../bubble.rs");
const TILE: &str = include_str!("../video_tile.rs");
const LAYER: &str = include_str!("../viewer.rs");
const WINDOW: &str = include_str!("../share_window.rs");
const FULL: &str = include_str!("../viewer_window.rs");

/// F482: in the call view, in the window of the share and in fullscreen, drawn
/// by the same code, from the place the model gives, inside the picture of the
/// share as it is displayed.
#[test]
fn the_bubble_is_drawn_in_the_three_places() {
    let layer = section(LAYER, "fn tile(", "\n    }");
    assert!(layer.contains("bubble::over(picture, bubble, room)"));
    assert!(section(LAYER, "fn bubble(", "\n    }").contains(".picture_size()"));
    let window = section(WINDOW, "impl Render for ShareWindow", "\n}");
    assert!(window.contains(".render(&self.viewer, surface, intents, window, cx)"));
    let full = section(FULL, "impl Render for FullscreenViewer", "\n}");
    assert!(full.contains(".render(&self.viewer, &self.surface, intents, window, cx)"));
    for render in [window, full] {
        assert!(render.contains(".children(bubble)"));
    }
    assert!(section(BUBBLE, "    pub(crate) fn render(", "\n    }").contains("layer(bubble,"));
    let drawn = section(BUBBLE, "fn layer(", "\n}");
    assert!(
        drawn.contains("picture: bubble.picture") && drawn.contains("within.rect(bubble.place)")
    );
}

/// F482: dragged, it goes where `client-core` bounds it; the webcam is
/// released with its window.
#[test]
fn a_drag_goes_through_the_bounds_of_the_picture() {
    let drawn = section(BUBBLE, "fn layer(", "\n}");
    assert!(drawn.contains("within.place_at(") && drawn.contains("VideoIntent::MoveBubble("));
    assert!(drawn.contains(".occlude()"));
    // On the element that has the click: a move does not enlarge it.
    let tile = section(TILE, "pub(crate) fn render(", "\n}");
    assert!(tile.contains("super::bubble::draggable(base, video)"));
    let close = section(WINDOW, "pub(crate) fn close(", "\n}");
    assert!(close.contains("&mut share.bubble.surface, None"));
    let close = section(FULL, "pub(crate) fn close(", "\n}");
    assert!(close.contains("&mut viewer.bubble.surface, None"));
}

/// F479: a click on the rectangle is not a click on the participant under it;
/// their name, beside it, opens their profile. Where there is no room for every
/// button, the last ones stay.
#[test]
fn a_click_on_a_webcam_is_not_one_on_its_owner() {
    let tile = section(TILE, "pub(crate) fn render(", "\n}");
    let clicked = section(tile, "Some(click) => base", "None =>");
    assert!(clicked.contains(".block_mouse_except_scroll()"));
    let seat = section(TILE, "fn over_seat(", "\n}");
    assert!(seat.contains("icons(tile, missing)"));
    assert_eq!(TILE.matches("icons(tile, 0)").count(), 2, "all elsewhere");
}

/// F477: an admin turns a webcam off where they stop a share.
#[test]
fn a_webcam_is_turned_off_from_the_channel_list() {
    let list = include_str!("../channel_videos.rs");
    let rows = section(list, "fn rows(", "\n}");
    assert!(rows.contains("channel.webcams.iter()") && rows.contains("channel.shares.iter()"));
    let row = section(list, "fn webcam_row(", "\n}");
    assert!(row.contains("webcam.turn_off.clone()") && row.contains("danger_chip("));
    assert!(include_str!("../channels.rs").contains("channel_videos::rows(channel, ctx)"));
}
