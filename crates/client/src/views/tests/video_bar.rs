//! The bar under the video (F528) by its sizes and its widths, measured with
//! the real font, and the room it leaves to the player (F532); the rest on its
//! text (the client has no rendering in tests).

use disvoice_client_core::app::{Neighbours, PlayerFill, StageRoom, TileRect, stage_layout};
use disvoice_client_core::i18n::{Lang, WatchLabel};
use disvoice_theme::BuiltIn;
use gpui::{Pixels, px};

use super::section;
use crate::fonts::width_of;
use crate::theme::{BarForm, Theme, built_in};
use crate::views::top_bar;
use crate::views::video_bar::{Part, hover};

const BAR: &str = include_str!("../video_bar.rs");
const PARTS: &str = include_str!("../video_bar/parts.rs");
const CALL: &str = include_str!("../call.rs");
const PAGE: &str = include_str!("../player_window.rs");

fn themes() -> [Theme; 2] {
    [BuiltIn::Light, BuiltIn::Dark].map(built_in)
}

/// Height of a line of GPUI.
fn line(text: Pixels) -> Pixels {
    text * 1.618
}

/// Height of the call bar on two rows: the voice link beside the volume, then
/// the buttons.
fn call_bar(t: &Theme) -> Pixels {
    let volume = line(t.text.caption) + t.space.xs + t.size.slider_handle;
    let leave = line(t.text.md) + (t.space.md + t.size.border) * 2.;
    volume + t.space.x2l + leave + (t.space.md + t.size.border) * 2.
}

/// The stage of the call view in the smallest main window, and the height of
/// what is under the bar.
fn smallest_call(t: &Theme) -> (Pixels, Pixels) {
    let (width, height) = t.size.window_min;
    let column = width - t.space.md * 4. - t.size.channels_column - t.size.members_column;
    let width = column - t.space.md * 2.;
    let bar = t.video_bar.height(t.video_bar.form(width), t.size.border);
    let under = t.space.md + call_bar(t) + t.space.md + t.space.x4l;
    let left = height - top_bar::height(t) - t.size.call_header - t.space.md - bar - under;
    (left, under)
}

fn player(width: Pixels, height: Pixels, fill: PlayerFill, t: &Theme) -> Option<TileRect> {
    let room = StageRoom {
        size: (width.into(), height.into()),
        row: None,
        gap: t.space.xl.into(),
        fill,
    };
    stage_layout(room, Neighbours::None).player
}

/// F532: at 860 × 600, watching with the bar, the player has its 200 × 200.
/// The height of the bar does not depend on what it says: it is the same in
/// French and in English, whoever watches.
#[test]
fn the_smallest_main_window_has_room_for_the_player() {
    for t in themes() {
        assert_eq!(t.size.window_min, (px(860.), px(600.)));
        let (height, _) = smallest_call(&t);
        let laid = player(px(316.), height, PlayerFill::Screen, &t);
        let laid = laid.unwrap_or_else(|| panic!("no room: {height:?}"));
        assert_eq!((laid.width, laid.height), (316., 200.));
    }
}

/// F532, F535: so has the smallest separate window; the player takes all that
/// the bar leaves.
#[test]
fn the_smallest_window_has_room_for_the_player() {
    for t in themes() {
        let (width, height) = t.size.player_window_min;
        let form = t.video_bar.form(width - t.space.md * 2.);
        let bar = t.video_bar.height(form, t.size.border) + t.space.md * 2.;
        let laid = player(width, height - bar, PlayerFill::Room, &t).expect("room");
        assert_eq!((laid.width, laid.height), (560., 334.));
    }
    let windows = include_str!("../player_windows.rs");
    assert!(section(windows, "fn separate_options(", "\n}").contains("player_window_min"));
}

/// F528: in fullscreen the player has what the bar leaves, then the whole
/// screen once the bar is gone.
#[test]
fn the_fullscreen_gives_the_place_of_the_bar_to_the_video() {
    for t in themes() {
        let screen = (px(1920.), px(1080.));
        let form = t.video_bar.form(screen.0 - t.space.md * 2.);
        assert_eq!(form, BarForm::Wide);
        let bar = t.video_bar.height(form, t.size.border) + t.space.md * 2.;
        let with = player(screen.0, screen.1 - bar, PlayerFill::Room, &t).expect("room");
        assert_eq!((with.width, with.height), (1920., 968.));
        let without = player(screen.0, screen.1, PlayerFill::Room, &t).expect("room");
        assert_eq!((without.width, without.height), (1920., 1080.));
    }
    let bar = section(PAGE, "fn bar(", "\n    }");
    assert!(bar.contains("self.view.video_bar(self.at)"));
    assert!(bar.contains("bar.map(|bar| video_bar::in_window(bar, &hints, pen))"));
}

/// F532: what each line holds is not higher than the line, and the lines not
/// higher than the bar, which keeps its height whatever it says.
#[test]
fn every_line_of_the_bar_holds_in_its_height() {
    for t in themes() {
        let border = t.size.border * 2.;
        let bar = &t.video_bar;
        assert!(bar.wide.texts >= line(t.text.sm) + line(t.text.caption) - px(1.));
        assert!(bar.narrow.texts >= line(t.text.sm).max(bar.narrow.main));
        for form in [BarForm::Wide, BarForm::Narrow] {
            let sizes = bar.of(form);
            assert!(sizes.main >= line(t.text.sm) + border, "{form:?}");
            // The frame of the speeds, its margin, then that of each.
            assert!(
                sizes.button >= line(t.text.caption) + border * 2.,
                "{form:?}"
            );
            assert!(sizes.button >= t.size.icon + border, "{form:?}");
            assert!(sizes.progress >= line(t.text.caption).max(t.size.slider_handle) - px(2.));
        }
        assert_eq!(bar.height(BarForm::Wide, t.size.border), px(96.));
        assert_eq!(bar.height(BarForm::Narrow, t.size.border), px(90.));
    }
    let measured = section(BAR, "fn request_layout(", "\n    }");
    assert!(measured.contains("sizes.height(sizes.form(width), border)"));
    for source in [BAR, PARTS] {
        assert!(!source.contains("flex_wrap"));
    }
}

/// Every button of who controls the video and watches it, side by side.
fn buttons(t: &Theme, form: BarForm, lang: Lang) -> Pixels {
    let sizes = t.video_bar.of(form);
    let border = t.size.border * 2.;
    let labels = match lang {
        Lang::Fr => ["\u{d7}1", "\u{d7}1,25", "\u{d7}1,5", "\u{d7}2"],
        Lang::En => ["\u{d7}1", "\u{d7}1.25", "\u{d7}1.5", "\u{d7}2"],
    };
    let speeds = labels.iter().fold(border * 2., |width, label| {
        let text = width_of(label, t.weight.semibold, t.text.caption);
        width + text + sizes.speed * 2. + border
    });
    // Pause, next, queue, two moves, stop.
    speeds + sizes.button * 6. + sizes.gap * 6.
}

/// What can take the place of "Watch" while the video is seen.
const SEEN: [WatchLabel; 4] = [
    WatchLabel::Watch,
    WatchLabel::Rejoin,
    WatchLabel::Resynchronize,
    WatchLabel::Retry,
];

/// The widest of these buttons.
fn widest<const N: usize>(labels: [WatchLabel; N], t: &Theme, lang: Lang) -> Pixels {
    let widths = labels.map(|label| {
        let text = width_of(label.text(lang), t.weight.semibold, t.text.sm);
        let icon = match label {
            WatchLabel::Watch => t.size.icon_sm + t.space.sm,
            _ => px(0.),
        };
        text + icon + (t.space.lg + t.size.border) * 2.
    });
    widths.into_iter().fold(px(0.), Pixels::max)
}

/// F528: every button is whole in both languages, at the least width of each
/// form, and the texts, which are cut, keep room to be read.
#[test]
fn every_button_holds_in_french_and_in_english() {
    for t in themes() {
        for lang in [Lang::Fr, Lang::En] {
            let (narrow, wide) = (&t.video_bar.narrow, &t.video_bar.wide);
            let inner = |width, side| width - (side + t.size.border) * 2.;

            let room = inner(px(316.), narrow.pad.0);
            assert_eq!(t.video_bar.form(px(316.)), BarForm::Narrow);
            let needed = buttons(&t, BarForm::Narrow, lang);
            assert!(needed <= room, "{lang:?}: {needed:?} in {room:?}");
            let texts = |main| room - main - narrow.gap;
            let seen = texts(widest(SEEN, &t, lang));
            assert!(seen >= px(150.), "{lang:?}: {seen:?}");
            // Why it is offered is then read whole in the place of the player.
            let apart = texts(widest([WatchLabel::OpenApart], &t, lang));
            assert!(apart >= px(90.), "{lang:?}: {apart:?}");

            let room = inner(t.video_bar.wide_from, wide.pad.0);
            assert_eq!(t.video_bar.form(t.video_bar.wide_from), BarForm::Wide);
            let rule = t.size.border + t.space.xs * 2.;
            let others = buttons(&t, BarForm::Wide, lang) + rule + wide.gap * 3.;
            let seen = room - others - widest(SEEN, &t, lang);
            // What is said while the video is seen is read whole.
            for note in [
                WatchLabel::Alone,
                WatchLabel::Behind,
                WatchLabel::NeedsClick,
            ] {
                let note = width_of(note.text(lang), t.weight.regular, t.text.caption);
                let said = note + t.size.icon_sm + t.space.sm;
                assert!(seen >= said, "{lang:?}: {said:?} in {seen:?}");
            }
            // It is then not among the moves too.
            let others = others - wide.button - wide.gap;
            let apart = room - others - widest([WatchLabel::OpenApart], &t, lang);
            assert!(apart >= px(200.), "{lang:?}: {apart:?}");
        }
    }
}

/// F533: in the call, a tooltip of the bar opens under the pointer and has room
/// there down to the bottom of the window: GPUI would otherwise open it above,
/// over the video.
#[test]
fn a_tooltip_of_the_bar_has_room_under_it() {
    for t in themes() {
        let (_, under) = smallest_call(&t);
        let lines = 5.;
        let tooltip = line(t.text.sm) * lines + (t.space.xs + t.size.border) * 2.;
        assert!(under >= tooltip, "{under:?} {tooltip:?}");
    }
    let floating = section(PARTS, "pub(super) fn on(", "\n    }");
    assert!(floating.contains("(Self::Floating, Some(text)) => drawn.tooltip("));
    assert_eq!(PARTS.matches(".tooltip(").count(), 1);
    assert!(!BAR.contains(".tooltip(") && !PAGE.contains(".tooltip("));
}

/// F533: in the windows of the player, a tooltip would be over the video: what
/// the pointer is on is read in the bar.
#[test]
fn in_its_windows_the_bar_says_what_the_pointer_is_on() {
    assert!(section(PAGE, "fn bar(", "\n    }").contains("Hints::Written {"));
    assert!(section(BAR, "fn in_call(", "\n}").contains("&Hints::Floating"));
    assert_eq!(BAR.matches("Hints::Floating").count(), 1);
    // The mouse goes on the video, or out: read from the system.
    let there = section(PAGE, "fn still_there(", "\n    }");
    assert!(there.contains("off_the_bar(seen, frame)") && there.contains("self.under = None"));
    assert!(section(PAGE, "fn hovered(", "\n    }").contains("page.still_there(cx)"));
    let (stop, next) = (Some(Part::Stop), Some(Part::Next));
    assert_eq!(hover(None, Part::Stop, true), stop);
    // From one to the other, in the two orders.
    assert_eq!(hover(stop, Part::Next, true), next);
    assert_eq!(hover(next, Part::Stop, false), next);
    assert_eq!(hover(next, Part::Next, false), None);
}

/// F533: over the player, the tooltips of the header open above the pointer.
#[test]
fn a_tooltip_of_the_header_is_not_under_the_player() {
    let buttons = section(CALL, "fn header_buttons(", "\n}");
    assert!(buttons.contains("if call.seats_the_player() {\n        TipSide::Above"));
    assert_eq!(buttons.matches(", side").count(), 3);
}

/// F528: the same bar before "Watch" and after: at the bottom of the call view
/// whatever is above, each part only drawn from what the model gives.
#[test]
fn the_bar_is_always_at_the_bottom_of_the_call() {
    let render = section(CALL, "fn render(", "\n}");
    assert!(render.contains("let bar = call.video_bar();"));
    let bar = render.find("bar.map(|bar| video_bar::in_call(bar, ctx))");
    assert!(render.find(".child(body.") < bar, "after the body");
    let card = section(BAR, "fn card(", "\n    }");
    for part in [
        "shared(self)",
        "parts::main(self)",
        "parts::help(self)",
        "mine(self)",
    ] {
        assert_eq!(card.matches(part).count(), 2, "{part}: in both forms");
    }
    // "Stop watching" at the very right.
    let mine = section(PARTS, "fn mine(", "\n}");
    assert!(mine.find(".children(moves)") < mine.find(".children(stop"));
}

/// F530, F538: greyed, "Watch" does nothing, whatever the way.
#[test]
fn a_greyed_button_does_nothing() {
    let main = section(PARTS, "pub(super) fn main(", "\n}");
    assert!(main.contains("None => base.opacity(t.opacity.disabled)"));
    let active = main.find("Some(intent) =>").expect("active");
    assert!(active < main.find("by_tab(").expect("keyboard"));
    assert_eq!(main.matches("on_click_here").count(), 1);
}

/// F528: every button and the progress of who controls take the keyboard, and
/// the progress of the others does not move.
#[test]
fn the_bar_is_reached_by_tab() {
    for name in ["fn main(", "fn speed(", "fn icon_button("] {
        assert!(section(PARTS, name, "\n}").contains("by_tab("), "{name}");
    }
    let progress = section(BAR, "fn progress(", "\n    }");
    assert!(progress.contains("if view.movable") && progress.contains("slider::still("));
}
