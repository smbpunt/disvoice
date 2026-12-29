//! What the views draw of the YouTube player (F530 to F538): its place by its
//! values, the rest on their text (the client has no rendering in tests).

use disvoice_client_core::app::{PlaybackIntent, PlayerRoom, ViewerMove};
use disvoice_client_core::player::{PlayerFrame, PlayerWindow};
use disvoice_theme::BuiltIn;
use gpui::{Bounds, point, px, size};

use super::outbound::sources;
use super::section;
use crate::theme::built_in;
use crate::views::player::{Laid, PlayerPlace};
use crate::views::player_layer::refused;
use crate::views::player_window::closed_by_system;

const CALL: &str = include_str!("../call.rs");
const PLAYER: &str = include_str!("../player.rs");
const LAYER: &str = include_str!("../player_layer.rs");
const PAGE: &str = include_str!("../player_window.rs");
const WINDOWS: &str = include_str!("../player_windows.rs");
const NOTICE: &str = include_str!("../watch_notice.rs");
const SHELL: &str = include_str!("../../shell.rs");
const ROOT: &str = include_str!("../../root.rs");

/// F532, F533: without a stage in the page nothing is known of the room, and a
/// place forgotten is not the last one.
#[test]
fn the_place_says_whether_there_is_room() {
    let place = PlayerPlace::default();
    assert_eq!(place.get().room(), PlayerRoom::Unknown);
    assert_eq!(Laid::NoRoom.room(), PlayerRoom::TooSmall);
    assert_eq!((Laid::NoRoom.frame(), Laid::Nowhere.frame()), (None, None));
    let at = Laid::At(Bounds::new(
        point(px(240.), px(180.5)),
        size(px(640.), px(360.)),
    ));
    assert_eq!(at.room(), PlayerRoom::Enough);
    let frame = PlayerFrame {
        x: 240.,
        y: 180.5,
        width: 640.,
        height: 360.,
    };
    assert_eq!(at.frame(), Some(frame));
    // Forgotten at each draw of the root, before the call view records it.
    let render = section(ROOT, "impl Render for Root", "\n}");
    let clear = render.find("self.places.clear()").expect("clear");
    assert!(clear < render.find("screen(&view, &ctx").expect("drawn"));
    let forgotten = section(include_str!("../mod.rs"), "impl Places", "\n}");
    assert!(forgotten.contains("self.player.clear()"));
    let prepaint = section(PLAYER, "fn prepaint(", "\n    }");
    assert!(prepaint.contains("self.place.record(player.map_or(Laid::NoRoom, Laid::At))"));
}

/// F530, F533: the web component has a single holder, which only does what the
/// model asks, and lays it after the draw that found its place.
#[test]
fn only_the_layer_holds_the_web_component() {
    for (name, code) in sources() {
        let test = name.starts_with("views/tests/");
        let holds = code.contains("PlayerSeat") || code.contains(".open(window");
        assert!(!holds || test || name == "views/player_layer.rs", "{name}");
    }
    assert_eq!(LAYER.matches("seat.apply(").count(), 1);
    assert!(LAYER.contains("while let Some(command) = commands.recv().await"));
    let follow = section(LAYER, "fn follow(", "\n    }");
    let placed = follow.find("self.seat.place(at, frame)").expect("placed");
    assert!(
        placed
            < follow
                .find("PlaybackIntent::Room(at, laid.room())")
                .expect("told")
    );
    let render = section(LAYER, "impl Render for PlayerLayer", "\n}");
    assert!(render.contains("window.defer("));
    // Drawn after the root, whose call view records the place.
    let shell = section(SHELL, "impl Render for Shell", "\n}");
    let app = shell.find(".child(app)").expect("root");
    assert!(app < shell.find(".child(self.player.clone())").expect("layer"));
}

/// F532: nothing of ours is laid over the player: what goes in its place is
/// one element, under it, and the buttons have their strip above.
#[test]
fn nothing_goes_over_the_player() {
    let render = section(CALL, "fn render(", "\n}");
    let banner = render.find("playback::strip(view, ctx)").expect("banner");
    let strip = render.find("player::strip(view, ctx)").expect("strip");
    let body = render.find(".child(body.").expect("body");
    assert!(banner < strip && strip < body);
    // Whatever else the call shows, who watches has the stage.
    assert!(render.contains("(Some(said), _) => player::stage(call, said, ctx)"));
    for floats in [".absolute()", "deferred", "anchored", ".occlude()"] {
        assert!(!PLAYER.contains(floats), "{floats}");
    }
    assert!(!section(PLAYER, "fn prepaint(", "\n    }").contains("absolute"));
}

/// F532: the strip keeps its height whatever it says, or the player would gain
/// and lose its room in turn.
#[test]
fn the_strip_is_always_one_line() {
    let strip = section(PLAYER, "fn strip<", "\n}");
    assert!(!strip.contains("flex_wrap") && !strip.contains("whitespace_normal"));
    assert!(section(PLAYER, "fn note(", "\n}").contains(".truncate()"));
    assert!(section(PLAYER, "fn action(", "\n}").contains("button.flex_none()"));
}

/// F533, F445: "nobody hears me" is written above the buttons of the call bar,
/// over the bottom of the call view: the stage keeps that room free.
#[test]
fn the_player_does_not_hide_that_nobody_hears_me() {
    let stage = section(PLAYER, "pub(crate) fn stage(", "\n}");
    assert!(stage.contains(".pb(t.space.x4l)"));
    let controls = include_str!("../controls.rs");
    let text = section(controls, "fn unheard_text(", "\n}");
    assert!(text.contains(".mb(t.space.sm)") && text.contains(".py(t.space.xs)"));
    assert!(text.contains(".text_size(t.text.sm)"));
    for theme in [BuiltIn::Light, BuiltIn::Dark] {
        let t = built_in(theme);
        // Lines of GPUI are 1.618 times as high as their text.
        let line = t.text.sm * 1.618;
        let text = line + (t.space.xs + t.size.border) * 2. + t.space.sm;
        // Bottom of the stage, room above the call bar, top of the call bar.
        let free = t.space.x4l + t.space.md + t.size.border + t.space.md;
        assert!(free >= text, "{free:?} {text:?}");
    }
}

/// F530, F538: greyed, "Watch" does nothing; the strip says why, with the help.
#[test]
fn a_greyed_button_does_nothing_and_help_is_beside() {
    let action = section(PLAYER, "fn action(", "\n}");
    assert!(action.contains("if on_click.is_some()") && action.contains("by_tab("));
    assert!(action.contains(".opacity(t.opacity.disabled)"));
    let strip = section(PLAYER, "fn strip<", "\n}");
    for shown in ["buttons(view, ctx)", "view.note", "view.help"] {
        assert!(strip.contains(shown), "{shown}");
    }
    let buttons = section(PLAYER, "fn buttons(", "\n}");
    for shown in ["view.main", "view.stop", "view.moves"] {
        assert!(buttons.contains(shown), "{shown}");
    }
    assert!(!buttons.contains("flex_wrap"));
}

/// F531: the window says each sentence and gives each link of the model, and
/// the settings let the agreement be taken back.
#[test]
fn the_agreement_is_drawn_whole() {
    let modals = include_str!("../modals.rs");
    assert!(modals.contains("ModalView::WatchAgreement(view) => watch_notice::dialog(view, ctx)"));
    let dialog = section(NOTICE, "fn dialog(", "\n}");
    for shown in ["view.title", "view.sentences.iter()", "view.links.iter()"] {
        assert!(dialog.contains(shown), "{shown}");
    }
    assert!(dialog.contains("click(&view.agree.intent)"));
    assert!(dialog.contains("click(&view.decline.intent)"));
    let appearance = include_str!("../appearance.rs");
    assert!(appearance.contains("watch_notice::settings(&view.watch, ctx)"));
    let settings = section(NOTICE, "fn settings(", "\n}");
    for shown in ["view.state", "view.withdraw", "&view.privacy"] {
        assert!(settings.contains(shown), "{shown}");
    }
}

/// F532, F535: in its own windows too, the banner and the buttons are above the
/// player, in their own room; the layer learns its place after the draw.
#[test]
fn a_window_of_the_player_has_nothing_over_it() {
    let render = section(PAGE, "impl Render for PlayerPage", "\n}");
    let parts = [
        ".child(banner)",
        ".child(player::strip(&view.watch, pen))",
        ".child(stage.flex_1().min_h_0())",
        ".child(laid.",
    ];
    let at = parts.map(|part| render.find(part).unwrap_or_else(|| panic!("{part}")));
    assert!(at.is_sorted(), "{at:?}");
    assert!(render.contains("window.defer(") && render.contains("layer.follow(at, place.get())"));
    assert!(render.contains("self.place.clear()"));
    for floats in [".absolute()", "deferred", "anchored", ".occlude()"] {
        assert!(!PAGE.contains(floats), "{floats}");
    }
}

/// F532: at its smallest, the separate window leaves 200 × 200 points under the
/// banner, its controls on three lines, and under the buttons.
#[test]
fn the_smallest_window_has_room_for_the_player() {
    for theme in [BuiltIn::Light, BuiltIn::Dark] {
        let t = built_in(theme);
        let (width, height) = t.size.player_window_min;
        let line = t.text.sm * 1.618;
        let button = line.max(t.size.icon_sm) + (t.space.xs + t.size.border) * 2.;
        let controls = button * 3. + t.space.sm * 2.;
        let banner = line * 2. + t.space.xs * 2. + controls;
        let banner = banner + (t.space.sm + t.size.border + t.space.md) * 2.;
        let strip = button + t.space.md;
        let left = height - banner - strip;
        assert!(left >= px(200.), "{left:?}");
        assert!(width >= px(200.));
    }
    assert!(section(WINDOWS, "fn separate_options(", "\n}").contains("player_window_min"));
}

/// F535: a window is only closed once its player is out of it, and only by
/// what follows the model: the system asks, and the model answers.
#[test]
fn a_window_closes_after_its_player() {
    let close = section(LAYER, "fn close(", "\n    }");
    let out = close.find("self.seat.vacate(at)").expect("out");
    assert!(out < close.find("self.windows.close(at, cx)").expect("closed"));
    for (name, code) in sources() {
        let test = name.starts_with("views/tests/");
        let closes = code.contains("windows.close(at");
        assert!(!closes || test || name == "views/player_layer.rs", "{name}");
    }
    let open = section(PAGE, "fn open(", "\n    }");
    assert!(open.contains("closing.send(Intent::Playback(closed_by_system(at)))"));
    assert!(open.contains("false"), "never by itself");
    // Escape still goes there once a button that had the keyboard is gone.
    assert!(open.contains("cx.on_focus_lost("));
}

/// F535: closed by the system, the separate window ends the video, fullscreen
/// goes back to where it came from; refused by the system, the video goes back
/// too.
#[test]
fn what_the_system_closes_or_refuses_is_told() {
    let exit = PlaybackIntent::Move(ViewerMove::ExitFullscreen);
    assert_eq!(closed_by_system(PlayerWindow::Fullscreen), exit);
    let stop = PlaybackIntent::Stop;
    assert_eq!(closed_by_system(PlayerWindow::Separate), stop);
    let back = ViewerMove::BringBack;
    assert_eq!(refused(PlayerWindow::Separate), back);
    let exit = ViewerMove::ExitFullscreen;
    assert_eq!(refused(PlayerWindow::Fullscreen), exit);
    // The main window put away tells the model, which closes them.
    let desktop = include_str!("../../desktop.rs");
    let hide = section(desktop, "fn hide(", "\n}");
    assert!(hide.contains("PlaybackIntent::MainWindowClosed"));
}

/// F533: the windows of the player are read with all the others, or nothing
/// would say that one covers another.
#[test]
fn the_windows_of_the_player_are_read_with_the_others() {
    let read = section(include_str!("../open_windows.rs"), "fn changes(", "\n    }");
    assert!(read.contains("self.player.open()") && read.contains(".chain(player.iter()"));
    assert!(read.contains("self.player.take_closed()"));
    for window in ["PlayerSeparate", "PlayerFullscreen"] {
        assert!(WINDOWS.contains(&format!("Some(WindowOf::{window})")));
    }
}

/// F535: with the chat displayed, the reminder is above the call bar, with its
/// two buttons.
#[test]
fn the_reminder_is_above_the_call_bar() {
    let source = include_str!("../call_bar.rs");
    let render = section(source, "fn render(", "\n}");
    let reminder = render.find("reminder(video, ctx)").expect("reminder");
    assert!(reminder < render.find(".child(bar)").expect("bar"));
    let drawn = section(source, "fn reminder(", "\n}");
    for shown in ["view.text", "&view.back", "&view.apart"] {
        assert!(drawn.contains(shown), "{shown}");
    }
}
