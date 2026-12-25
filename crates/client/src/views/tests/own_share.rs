//! What the views draw of my own share and of who watches, checked on their
//! text (the client has no rendering in tests).

use super::section;

/// F459: my own share has its place in the mosaic and its own images, never
/// those of the server; its size is reported to nobody, no version being asked
/// for. Its picture is painted by the layer, as the others.
#[test]
fn my_share_is_drawn_from_its_own_images() {
    let mosaic = include_str!("../mosaic.rs");
    assert!(section(mosaic, "fn prepaint(", "\n    }").contains("zip(layout.mine)"));
    assert!(section(mosaic, "fn paint(", "\n    }").contains("&mut self.mine"));
    assert!(!mosaic.contains("VideoSurface"));
    let surface = section(include_str!("../video.rs"), "fn new(", "\n    }");
    assert!(surface.contains("ViewerFeed::Own => (&videos.own, None)"));
}

/// F459, F460: hidden or put back from the channel list; who watches is what
/// the model says, on the row, the tile, the window of the share and its
/// fullscreen, whole in a tooltip.
#[test]
fn the_row_and_the_tile_say_who_watches() {
    let list = include_str!("../channel_videos.rs");
    let chip = section(list, "fn own_chip(", "\n}");
    assert!(chip.contains("VideoIntent::ToggleOwnShare"));
    assert!(section(list, "fn share_line(", "\n}").contains("own_chip(own, ctx)"));
    let row = section(list, "fn share_row(", "\n}");
    assert!(row.contains("watchers_row(share, ctx)"));
    let row = section(list, "fn watchers_row(", "\n}");
    let name = section(include_str!("../video_tile.rs"), "fn name(", "\n}");
    assert!(row.contains("watchers.clone()?") && name.contains("watchers.clone()"));
    let window = include_str!("../share_window.rs");
    let window = section(window, "fn controls(", "\n}");
    let full = include_str!("../viewer_window.rs");
    let full = section(full, "impl Render for FullscreenViewer", "\n}");
    for drawn in [row, name, window, full] {
        assert!(drawn.contains("watchers") && drawn.contains("text, "));
    }
    let widget = section(include_str!("../widgets.rs"), "fn watchers(", "\n}");
    assert!(widget.contains(".truncate()") && widget.contains(".tooltip(Tooltip::text(text))"));
}

/// F473: what keeps the webcam from going out is said beside its indicator.
#[test]
fn a_webcam_nobody_sees_is_said_in_the_bar() {
    let bar = section(include_str!("../call_bar.rs"), "fn share(", "\n}");
    assert!(bar.contains("share.webcam_error") && bar.contains(".children(webcam_error)"));
}
