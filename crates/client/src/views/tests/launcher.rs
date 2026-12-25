//! What the launcher of the shares draws, checked on the text of its views
//! (the client has no rendering in tests).

use super::{outbound, section};

/// F467, F480: the launcher leaves a place for its preview, and only the layer
/// paints an image there; the call loses nothing by it.
#[test]
fn the_preview_is_painted_by_the_layer_alone() {
    let launcher = include_str!("../launcher.rs");
    let preview = section(launcher, "fn preview(", "\n}");
    assert!(preview.contains("ctx.video_places.marker(*video)"));
    assert!(!launcher.contains("VideoSurface"));
    let sources = outbound::sources().into_iter();
    let painting: Vec<_> = sources
        .filter(|(_, source)| source.contains("VideoSurface::preview("))
        .map(|(name, _)| name)
        .filter(|name| !name.contains("tests"))
        .collect();
    assert_eq!(painting, ["views/viewer.rs"]);
    let layer = section(include_str!("../viewer.rs"), "impl Render for", "\n}");
    assert!(layer.contains("self.preview.clone()") && layer.contains("in_place(video"));
}

/// F480, F486: an image no longer shown leaves the atlas of the window, the
/// preview as the thumbnails; the preview reports no size to the model.
#[test]
fn an_image_no_longer_shown_leaves_the_window() {
    let layer = section(include_str!("../viewer.rs"), "fn set_preview(", "\n    }");
    assert!(layer.contains("surface.release(window)"));
    let thumbnails = section(
        include_str!("../launcher/sources.rs"),
        "fn follow(",
        "\n    }",
    );
    assert!(thumbnails.contains("extract_if(gone)") && thumbnails.contains("drop_image(image)"));
    let video = include_str!("../video.rs");
    assert!(section(video, "fn preview(", "\n    }").contains("drawn: None"));
}

/// F486: the window hidden in the notification area closes the launcher, and
/// releases its camera with it.
#[test]
fn hiding_the_window_closes_the_launcher() {
    let hide = section(include_str!("../../desktop.rs"), "fn hide(", "\n}");
    assert!(hide.contains("Intent::Launcher(LauncherIntent::Close)"));
}

/// F448, F469: a greyed tab says why and sends nothing.
#[test]
fn a_greyed_tab_says_why_and_sends_nothing() {
    let drawn = section(include_str!("../launcher.rs"), "fn source_tab(", "\n}");
    let greyed = &drawn[drawn.find("return tab(").expect("usable tab")..];
    let greyed = &greyed[greyed.find("};").expect("end")..];
    assert!(greyed.contains("Tooltip::text(reason.clone())"));
    assert!(!greyed.contains("on_click") && !greyed.contains("Intent"));
}

/// F450, F458: the tiles and the rows of the menu send what the model gives
/// them, and nothing of their own.
#[test]
fn tiles_and_menu_rows_send_what_the_model_says() {
    let sources = include_str!("../launcher/sources.rs");
    let tile = section(sources, "fn tile(", "\n}");
    assert!(tile.contains("on_click(view.intent.clone())"));
    assert!(!sources.contains("Intent::"));
    let bar = include_str!("../call_bar.rs");
    let menu = section(bar, "fn share_menu(", "\n}");
    assert!(menu.contains("on_click_here(row.intent.clone())"));
    // Of its own, only its closing, by a click elsewhere.
    assert_eq!(menu.matches("Intent::").count(), 2);
    assert!(menu.contains("Intent::Launcher(LauncherIntent::CloseMenu)"));
}
