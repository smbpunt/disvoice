//! The panels, drawn apart and replayed by GPUI (I1 of
//! `docs/PERFORMANCES.md`): who draws, and what a replayed panel keeps.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::app::{
    CenterView, Field, Intent, MainView, MeasureCase, SpeakingView, VideoId,
};
use disvoice_client_core::i18n::Lang;
use gpui::{
    AppContext as _, AvailableSpace, Context, Entity, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Pixels, Point, Render, Styled as _, TestAppContext, Window, canvas, div,
    point, px, size,
};

use super::harness::{Drawn, decoded, messages};
use super::voice::{call, in_voice};
use crate::panels::Panel;
use crate::panels::PanelKind::{self, CallBar, Center, Channels, Cover, Notices, Side, TopBar};
use crate::theme;
use crate::views::top_bar;
use crate::views::widgets::photo_ready;

/// What a server shows.
const SHOWN: [PanelKind; 4] = [TopBar, Channels, Center, Side];

/// A point of the panel, from its top left corner.
fn inside(drawn: &mut Drawn<'_>, kind: PanelKind, x: f32, y: f32) -> Point<Pixels> {
    let size = drawn.root(|_, _, cx| theme::current(cx).size.clone());
    let space = drawn.root(|_, _, cx| theme::current(cx).space.md);
    let left = match kind {
        Channels => space,
        Center => space * 2. + size.channels_column,
        Side => px(1100.) - space - size.members_column,
        TopBar | Notices | CallBar | Cover => px(0.),
    };
    let top = drawn.root(|_, _, cx| top_bar::height(&theme::current(cx)));
    point(left + px(x), top + px(y))
}

/// The pictures of the thread and those of the members stay decoded and shown
/// while the other panel draws, a hundred times.
#[gpui::test]
fn the_pictures_of_a_panel_stay_while_another_is_drawn(cx: &mut TestAppContext) {
    let mut drawn = Drawn::thread(MeasureCase::Gif, cx);
    drawn.until("the GIF at the bottom", |root, cx| {
        let shown = decoded(root, cx);
        shown.0.len() > 1 && shown.1.len() == 1
    });
    let shown = drawn.root(|root, _, cx| decoded(root, cx));
    let held =
        |drawn: &mut Drawn<'_>| drawn.panel(Center, |panel, cx| panel.pictures.read(cx).len(cx));
    // What the last scroll left goes with one more draw of the thread.
    drawn.draw();
    drawn.draw();
    let count = held(&mut drawn);
    for other in [Channels, Side, TopBar] {
        for _ in 0..100 {
            drawn.panel(other, |_, cx| cx.notify());
            drawn.cx.run_until_parked();
        }
        assert_eq!(drawn.root(|root, _, cx| decoded(root, cx)), shown);
        assert_eq!(held(&mut drawn), count, "nothing dropped, nothing more");
    }
}

/// The same for the members, whose pictures the thread shows too, at the same
/// size or not: scrolling it takes none away from them.
#[gpui::test]
fn the_pictures_of_the_members_stay_while_the_thread_scrolls(cx: &mut TestAppContext) {
    let mut drawn = Drawn::thread(MeasureCase::Photos, cx);
    let ready = |root: &crate::root::Root, cx: &gpui::App| {
        let side = root.panels.get(Side).read(cx);
        let (pictures, diameter) = (side.pictures.read(cx), theme::current(cx).size.avatar_md);
        let mut photos = root.view.photos.iter();
        photos.len() == 50 && photos.all(|(photo, _)| photo_ready(pictures, photo, diameter, cx))
    };
    drawn.until("the 50 photos", ready);
    let over = inside(&mut drawn, Center, 200., 300.);
    drawn
        .events()
        .simulate_mouse_move(over, None, Modifiers::none());
    drawn.settle();
    let before = drawn.draws();
    for _ in 0..100 {
        drawn.wheel(over, 40.);
    }
    let count = |draws: &[(PanelKind, usize)], kind| {
        draws
            .iter()
            .find(|(one, _)| *one == kind)
            .map(|(_, count)| *count)
    };
    let after = drawn.draws();
    assert!(count(&after, Center) >= count(&before, Center).map(|count| count + 100));
    assert_eq!(count(&after, Side), count(&before, Side));
    assert!(drawn.root(|root, _, cx| ready(root, cx)));
}

/// A wheel over the thread, a caret that blinks, someone who speaks, the
/// pointer over the channels: each draws its panel, and no other.
#[gpui::test]
fn what_moves_draws_its_panel_alone(cx: &mut TestAppContext) {
    let mut drawn = Drawn::thread(MeasureCase::Witness, cx);
    in_voice(&mut drawn, SpeakingView::Silent);
    drawn.settle();
    let thread = inside(&mut drawn, Center, 200., 300.);
    let channels = inside(&mut drawn, Channels, 60., 110.);
    drawn
        .events()
        .simulate_mouse_move(thread, None, Modifiers::none());

    let wheel = drawn.drawn_by(|drawn| drawn.wheel(thread, 30.));
    assert_eq!(wheel, [Center]);
    let blink = drawn.drawn_by(|drawn| {
        drawn.root(|root, _, cx| {
            let field = root.input(Field::Composer, cx).cloned().expect("composer");
            field.update(cx, |_, cx| cx.notify());
        });
    });
    assert_eq!(blink, [Center]);
    in_voice(&mut drawn, SpeakingView::Silent);
    let speech = drawn.drawn_by(|drawn| in_voice(drawn, SpeakingView::Speaking));
    assert_eq!(speech, [Channels]);
    drawn
        .events()
        .simulate_mouse_move(channels, None, Modifiers::none());
    let next = channels + point(px(0.), px(400.));
    let hover = drawn.drawn_by(|drawn| {
        drawn
            .events()
            .simulate_mouse_move(next, None, Modifiers::none());
    });
    assert_eq!(hover, [Channels]);
    let nothing = drawn.drawn_by(|drawn| drawn.edit(|_| {}));
    assert_eq!(nothing, []);
}

/// F228, R1: what is in no part of the screen draws everything again: other
/// theme, language, size of the window, or focus asked for by the model.
#[gpui::test]
fn what_changes_the_whole_window_draws_it_all(cx: &mut TestAppContext) {
    let mut drawn = Drawn::thread(MeasureCase::Witness, cx);
    let theme = drawn.drawn_by(|drawn| {
        drawn.edit(|view| {
            let dark = disvoice_theme::BuiltIn::Dark.theme().expect("theme");
            let light = disvoice_theme::BuiltIn::Light.theme().expect("theme");
            view.theme = Arc::new(if *view.theme == dark { light } else { dark });
        });
    });
    assert_eq!(theme, SHOWN);
    let lang = drawn.drawn_by(|drawn| {
        drawn.edit(|view| {
            view.lang = match view.lang {
                Lang::Fr => Lang::En,
                Lang::En => Lang::Fr,
            }
        });
    });
    assert_eq!(lang, SHOWN);
    let resized = drawn.drawn_by(|drawn| drawn.events().simulate_resize(size(px(950.), px(700.))));
    assert_eq!(resized, SHOWN);
    let focus = drawn.drawn_by(|drawn| {
        drawn.edit(|view| {
            view.focus = Some(Field::Search);
            view.focus_revision += 1;
        });
    });
    assert_eq!(focus, SHOWN);
}

/// Under the settings page, only the page draws; back, the panels do.
#[gpui::test]
fn the_settings_page_draws_alone(cx: &mut TestAppContext) {
    let mut drawn = Drawn::thread(MeasureCase::Witness, cx);
    drawn.open_settings();
    assert_eq!(drawn.drawn_by(Drawn::draw), [Cover]);
    let back = drawn.drawn_by(Drawn::close_settings);
    assert!(SHOWN.iter().all(|kind| back.contains(kind)), "{back:?}");
}

/// F226: the menu of a message goes over the members column and stays there,
/// on top and clickable, whichever of the two panels GPUI replays.
#[gpui::test]
fn a_menu_that_leaves_its_panel_stays_over_the_next_one(cx: &mut TestAppContext) {
    let mut drawn = Drawn::thread(MeasureCase::Photos, cx);
    let edge = inside(&mut drawn, Side, -30., 300.);
    let open = |root: &crate::root::Root, _: &gpui::App| {
        messages(&root.view)
            .iter()
            .any(|message| message.menu_open())
    };
    let mut events = drawn.events();
    events.simulate_mouse_move(edge, None, Modifiers::none());
    events.simulate_mouse_down(edge, MouseButton::Right, Modifiers::none());
    drawn.until("the menu", open);
    drawn.draw_alone(Side, 30);
    drawn.draw_alone(Channels, 30);
    // Its first entry, "React", over the column: the click reaches it, not
    // the member under it, and does more than a press outside of the menu.
    let entry = edge + point(px(80.), px(18.));
    assert!(entry.x > inside(&mut drawn, Side, 0., 0.).x);
    drawn.events().simulate_click(entry, Modifiers::none());
    drawn.until("the emoji picker", |root, cx| {
        let MainView::Server(server) = &root.view.main else {
            return false;
        };
        !open(root, cx) && server.chat().is_some_and(|chat| chat.picker.is_some())
    });
    assert!(drawn.root(|root, _, _| root.view.modal.is_none()));
}

/// The field keeps the keyboard, and what is typed reaches it, while GPUI
/// replays its panel; Tab goes on to where the model says.
#[gpui::test]
fn a_replayed_field_keeps_the_keyboard(cx: &mut TestAppContext) {
    let mut drawn = Drawn::thread(MeasureCase::Witness, cx);
    drawn.draw_alone(Channels, 5);
    drawn.events().simulate_input("bon");
    drawn.draw_alone(Side, 5);
    drawn.events().simulate_input("jour");
    drawn.until("the text", |root, _| {
        let field = root.view.field(Field::Composer);
        field.is_some_and(|field| field.text == "bonjour")
    });

    drawn.send(Intent::OpenAddServer);
    let focused =
        |field| move |root: &crate::root::Root, _: &gpui::App| root.view.focus == Some(field);
    drawn.until("the dialog", focused(Field::Host));
    // The field that gets the focus asks for one more draw.
    drawn.draw();
    drawn.draw_alone(Center, 5);
    drawn.events().simulate_keystrokes("tab");
    drawn.until("the next field", focused(Field::Port));
    drawn.settle();
    let port = drawn.root(|root, window, cx| {
        use gpui::Focusable as _;
        let field = root.input(Field::Port, cx).expect("port");
        field.focus_handle(cx).is_focused(window)
    });
    assert!(port);
}

/// The call bar and the lines over the main part are as high as their
/// content, which wraps when room is short; the top row as high as announced.
#[gpui::test]
fn a_panel_has_the_height_of_its_content(cx: &mut TestAppContext) {
    let mut drawn = Drawn::thread(MeasureCase::Witness, cx);
    let mut bars = Vec::new();
    for width in [1500., 860.] {
        drawn.events().simulate_resize(size(px(width), px(700.)));
        drawn.settle();
        in_voice(&mut drawn, SpeakingView::Silent);
        drawn.edit(|view| view.notice = Some("A notice. ".repeat(14)));
        for kind in [CallBar, Notices] {
            let given = drawn.panel(kind, |panel, _| panel.height.expect("measured"));
            assert_eq!(given.1, natural(&mut drawn, kind, given.0), "{kind:?}");
            bars.push(given.1);
        }
        let top = drawn.root(|_, _, cx| top_bar::height(&theme::current(cx)));
        assert_eq!(top, natural(&mut drawn, TopBar, px(width)));
    }
    assert!(
        bars[2] > bars[0] || bars[3] > bars[1],
        "one wraps: {bars:?}"
    );
}

/// Height the content of the panel takes by itself at this width.
fn natural(drawn: &mut Drawn<'_>, kind: PanelKind, width: Pixels) -> Pixels {
    let panel = drawn.root(|root, _, _| root.panels.get(kind).clone());
    let height = Rc::new(Cell::new(px(0.)));
    let alone = Alone {
        panel,
        width,
        height: Rc::clone(&height),
    };
    let alone = drawn.cx.update(|cx| cx.new(|_| alone));
    let room = size(AvailableSpace::Definite(width), AvailableSpace::MinContent);
    drawn.events().draw(Point::default(), room, |_, _| alone);
    height.get()
}

/// The content of a panel, out of its place, which records its height.
struct Alone {
    panel: Entity<Panel>,
    width: Pixels,
    height: Rc<Cell<Pixels>>,
}

impl Render for Alone {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        let height = Rc::clone(&self.height);
        let record = canvas(
            move |bounds, _, _| height.set(bounds.size.height),
            |_, (), _, _| {},
        );
        div()
            .relative()
            .w(self.width)
            .font_family(theme.font.ui)
            .text_size(theme.text.md)
            .child(self.panel.read(cx).content(window, cx))
            .child(record.absolute().inset_0())
    }
}

/// F185: the place of a video stays recorded while GPUI replays the call view,
/// follows it when it moves, and goes with it.
#[gpui::test]
fn the_place_of_a_video_stays_with_its_replayed_view(cx: &mut TestAppContext) {
    let mut drawn = Drawn::thread(MeasureCase::Witness, cx);
    let video = drawn.root(|root, _, _| {
        let MainView::Server(server) = &root.view.main else {
            panic!("a server");
        };
        VideoId::share(server.members.members[0].user)
    });
    drawn.edit_server(|server| {
        let call = call(server, video);
        server.center = CenterView::Call(Box::new(call));
    });
    let place =
        |drawn: &mut Drawn<'_>| drawn.panel(Center, |panel, _| panel.video_places.at(video));
    let first = place(&mut drawn).expect("recorded");
    drawn.draw_alone(Channels, 20);
    assert_eq!(place(&mut drawn), Some(first));
    drawn.edit(|view| view.notice = Some("A notice".into()));
    let lower = place(&mut drawn).expect("recorded");
    assert!(lower.top() > first.top(), "{lower:?} {first:?}");
    drawn.open_settings();
    assert_eq!(place(&mut drawn), None);
}
