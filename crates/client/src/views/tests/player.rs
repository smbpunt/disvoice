//! What the views draw of the YouTube player (F530 to F538): its place by its
//! values, the rest on their text (the client has no rendering in tests).

use disvoice_client_core::app::PlayerRoom;
use disvoice_client_core::player::PlayerFrame;
use disvoice_theme::BuiltIn;
use gpui::{Bounds, point, px, size};

use super::outbound::sources;
use super::section;
use crate::theme::built_in;
use crate::views::player::{Laid, PlayerPlace};

const CALL: &str = include_str!("../call.rs");
const PLAYER: &str = include_str!("../player.rs");
const LAYER: &str = include_str!("../player_layer.rs");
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
    let clear = render.find("self.player_place.clear()").expect("clear");
    assert!(clear < render.find("screen(&view, &ctx").expect("drawn"));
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
    assert_eq!(LAYER.matches(".seat.apply(").count(), 1);
    assert!(LAYER.contains("while let Some(command) = commands.recv().await"));
    let follow = section(LAYER, "fn follow(", "\n    }");
    let placed = follow.find("self.seat.place(frame)").expect("placed");
    assert!(placed < follow.find("PlaybackIntent::Room(").expect("told"));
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
    let strip = section(PLAYER, "fn strip(", "\n}");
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
    let strip = section(PLAYER, "fn strip(", "\n}");
    for shown in ["view.main", "view.stop", "view.note", "view.help"] {
        assert!(strip.contains(shown), "{shown}");
    }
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
