//! The "GIF" tab really laid out by GPUI, in a window that is never on screen
//! (F588). The font of the tests is wider than the one of the application: what
//! fits here fits there.

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_client_core::app::{
    ActionView, AdminGifsView, AdminTab, AppView, ArmTarget, ChannelId, ConfirmView, EditTarget,
    Field, GestureIntent, GifCellView, GifChangesView, GifId, GifIntent, GifListBody,
    GifListFooter, GifListView, GifSearchView, Intent, NameFieldView, NameView, PencilView,
    ThumbnailView,
};
use disvoice_client_core::i18n::Lang;
use disvoice_theme::BuiltIn;
use gpui::{
    AppContext as _, Bounds, Context, Entity, IntoElement, Modifiers, ParentElement as _, Pixels,
    Render, ScrollDelta, ScrollWheelEvent, Styled as _, TestAppContext, VisualTestContext, Window,
    div, point, px, size,
};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::watch;

use crate::backdrop::Backdrop;
use crate::chat_list::ChatList;
use crate::intents::Intents;
use crate::text_input::TextInput;
use crate::theme;
use crate::views::attachments::{NearPictures, PictureCache};
use crate::views::select::OpenList;
use crate::views::{Ctx, admin, admin_gifs};

const LONG: &str = "un nom de GIF vraiment interminable, bien plus large que sa case";
/// The least width of the window, then on each side of the third column.
const WIDTHS: [f32; 4] = [860., 999., 1_000., 1_750.];

/// The page on this tab, the column of its tabs left empty.
struct Page {
    view: AdminGifsView,
    intents: Intents,
    inputs: Vec<Entity<TextInput>>,
    chat_list: ChatList,
    open_list: OpenList,
    pictures: Entity<PictureCache>,
    backdrop: Entity<Backdrop>,
    near: NearPictures,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        self.open_list.window.set(window.viewport_size());
        self.near.after_draw(window, &self.intents);
        let ctx = Ctx {
            theme: &t,
            lang: Lang::Fr,
            intents: &self.intents,
            inputs: &self.inputs,
            chat_list: &self.chat_list,
            log_file: &PathBuf::new(),
            video_places: &Default::default(),
            player_place: &Default::default(),
            title_zones: &Default::default(),
            open_list: &self.open_list,
            pictures: &self.pictures,
            near: &self.near,
            thumbnails: &Default::default(),
            queue_scroll: &Default::default(),
            list_moves: &Default::default(),
            role_moves: &Default::default(),
            backdrop: &self.backdrop,
        };
        let nav = div().flex_none().w(t.size.settings_column).h_full();
        let tab = admin_gifs::gifs_tab(&self.view, &ctx, cx);
        let centre = admin::framed(&t).child(admin::scrolled(AdminTab::Gifs, tab, &t).size_full());
        div()
            .size_full()
            .text_size(t.text.md)
            .child(admin::columns(nav, centre, None, &t))
    }
}

fn gif(index: usize) -> GifId {
    GifId::new(format!("g{index:02}")).unwrap()
}

/// How the last cell is.
#[derive(Clone, Copy, PartialEq)]
enum Last {
    AtRest,
    Armed,
    Refused,
}

fn cell(index: usize, last: Last) -> GifCellView {
    let group = EditTarget::for_interface_tests(ChannelId::new(5).unwrap());
    let EditTarget::Group(server, _) = group else {
        panic!("{group:?}");
    };
    let target = EditTarget::Gif(server, gif(index));
    let editing = (last == Last::Refused).then(|| NameFieldView {
        target: target.clone(),
        error: Some(LONG.into()),
    });
    let hint = "Renommer".to_owned();
    GifCellView {
        server,
        gif: gif(index),
        name: LONG.into(),
        width: 400,
        height: 300,
        thumbnail: ThumbnailView::Waiting,
        plays: false,
        animation: None,
        changes: Some(GifChangesView {
            name: NameView {
                text: LONG.into(),
                pencil: Some(PencilView { target, hint }),
                editing,
            },
            remove: ConfirmView {
                target: ArmTarget::Gif(server, gif(index)),
                armed: last == Last::Armed,
                label: String::new(),
                question: "Supprimer ?".into(),
                hint: String::new(),
            },
        }),
    }
}

fn action(intent: GifIntent) -> ActionView {
    ActionView {
        label: "Vider".into(),
        intent: Intent::Gifs(intent),
    }
}

fn view(count: usize, last: Last) -> AdminGifsView {
    let state = |index| {
        if index + 1 == count {
            last
        } else {
            Last::AtRest
        }
    };
    AdminGifsView {
        state: "Banque de GIF activée".into(),
        toggle: Some(action(GifIntent::More)),
        hint: None,
        import: Some("Importer des GIF…".into()),
        list: Some(GifListView {
            key: 1,
            body: GifListBody::Cells((0..count).map(|index| cell(index, state(index))).collect()),
            footer: GifListFooter::More(action(GifIntent::More)),
        }),
        search: Some(GifSearchView {
            field: Default::default(),
            clear: Some(action(GifIntent::ClearSearch)),
        }),
        imports: vec![LONG.into(), LONG.into()],
        clear_imports: Some(action(GifIntent::ClearImports)),
        error: None,
    }
}

type Rig<'a> = (UnboundedReceiver<Intent>, &'a mut VisualTestContext);

fn page(cx: &mut TestAppContext, (width, height): (f32, f32), view: AdminGifsView) -> Rig<'_> {
    cx.update(|cx| {
        theme::install(BuiltIn::Dark.theme().unwrap().into(), cx);
        crate::keys::bind(unbounded_channel().0, cx);
    });
    let (sender, sent) = unbounded_channel();
    let intents = Intents::new(sender);
    let screen = Arc::new(AppView::for_interface_tests().expect("a theme"));
    let (_, cx) = cx.add_window_view(|window, cx| Page {
        view,
        inputs: [Field::GifQuery, Field::Rename]
            .map(|field| cx.new(|cx| TextInput::new(field, cx)))
            .into(),
        chat_list: ChatList::new(intents.clone()),
        open_list: OpenList::new(cx.focus_handle()),
        pictures: PictureCache::new(cx.entity_id(), cx),
        backdrop: cx.new(|cx| Backdrop::new(watch::channel(screen).1, &[], window, cx)),
        near: NearPictures::default(),
        intents,
    });
    cx.simulate_resize(size(px(width), px(height)));
    cx.run_until_parked();
    (sent, cx)
}

/// Where an element was last drawn; the last of its name.
fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name).expect(name)
}

#[track_caller]
fn within(inner: Bounds<Pixels>, outer: Bounds<Pixels>, what: &str) {
    assert!(
        inner.left() >= outer.left() && inner.right() <= outer.right(),
        "{what}: {inner:?} out of {outer:?}"
    );
}

/// F588, F576: at each width the cells share the grid, two or three to a row;
/// the pencil, the trash with its question and the field stay in their cell,
/// whose height does not change.
#[gpui::test]
fn a_cell_holds_its_commands(cx: &mut TestAppContext) {
    for width in WIDTHS {
        let columns = if width < 1_000. { 2 } else { 3 };
        let mut heights = Vec::new();
        for last in [Last::AtRest, Last::Armed, Last::Refused] {
            let mut cx = cx.clone();
            let (_, cx) = page(&mut cx, (width, 600.), view(columns, last));
            let (grid, cell) = (bounds(cx, "gif-grid"), bounds(cx, "gif-cell"));
            assert!((grid.right() - cell.right()).abs() < px(1.), "{width}");
            let share = grid.size.width / columns as f32;
            assert!(cell.size.width > share * 0.9, "{width}: {cell:?}");
            within(bounds(cx, "confirm"), cell, "trash");
            within(bounds(cx, "pencil"), cell, "pencil");
            if last == Last::Armed {
                within(bounds(cx, "question"), cell, "question");
            }
            if last == Last::Refused {
                let field = bounds(cx, "name-field");
                within(field, cell, "field");
                assert!(field.right() <= bounds(cx, "confirm").left());
                assert!(field.top() >= cell.top() && field.bottom() <= cell.bottom());
                assert!(bounds(cx, "name-refusal").top() >= field.bottom());
            }
            heights.push(cell.size.height);
        }
        assert!(heights.iter().all(|height| *height == heights[0]));
    }
}

/// F588: the grid takes the height the window leaves, and keeps enough of it in
/// a low one.
#[gpui::test]
fn the_grid_takes_the_height_left(cx: &mut TestAppContext) {
    let height = |cx: &TestAppContext, height| {
        let mut cx = cx.clone();
        let (_, cx) = page(&mut cx, (1_440., height), view(30, Last::AtRest));
        let least = cx.update(|_, cx| theme::current(cx).gif_grid.min_height);
        (bounds(cx, "gif-grid").size.height, least)
    };
    let (low, least) = height(cx, 400.);
    assert_eq!(low, least);
    let (high, _) = height(cx, 1_000.);
    let (higher, _) = height(cx, 1_200.);
    assert!(high > least);
    assert_eq!(higher - high, px(200.));
}

fn all(sent: &mut UnboundedReceiver<Intent>) -> Vec<Intent> {
    std::iter::from_fn(|| sent.try_recv().ok()).collect()
}

/// F569, F571, F588: the pencil and the trash name the GIF of their cell; the
/// crosses act at once.
#[gpui::test]
fn each_command_names_its_gif(cx: &mut TestAppContext) {
    let (mut sent, cx) = page(cx, (1_440., 900.), view(3, Last::AtRest));
    all(&mut sent);
    let changes = cell(2, Last::AtRest).changes.expect("an admin");
    let pencil = changes.name.pencil.expect("a pencil").target;
    for (pressed, expected) in [
        ("pencil", Intent::Gesture(GestureIntent::EditName(pencil))),
        (
            "confirm",
            Intent::Gesture(GestureIntent::Arm(changes.remove.target)),
        ),
        ("clear-imports", Intent::Gifs(GifIntent::ClearImports)),
        ("clear-search", Intent::Gifs(GifIntent::ClearSearch)),
    ] {
        let at = bounds(cx, pressed).center();
        cx.simulate_click(at, Modifiers::none());
        assert_eq!(all(&mut sent), [expected], "{pressed}");
    }
}

/// F569: the model hears of the GIFs really on screen: the first row, which
/// GPUI measures wherever the grid is, is not once it is scrolled away.
#[gpui::test]
fn the_first_row_scrolled_away_is_not_on_screen(cx: &mut TestAppContext) {
    let (_, cx) = page(cx, (1_440., 600.), view(30, Last::AtRest));
    let drawn = |cx: &mut VisualTestContext| {
        let root = cx.update(|window, _| window.root::<Page>().flatten());
        let root = root.expect("the page");
        root.read_with(cx, |page, _| page.near.drawn_gifs())
    };
    assert!(drawn(cx).contains(&gif(0)));
    let position = bounds(cx, "gif-grid").center();
    cx.simulate_event(ScrollWheelEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-900.))),
        ..Default::default()
    });
    cx.run_until_parked();
    let shown = drawn(cx);
    assert!(!shown.contains(&gif(0)) && !shown.is_empty(), "{shown:?}");
}
