//! The "Channels" tab really laid out by GPUI, in a window that is never on
//! screen (F576, F580, F582, F583). The font of the tests is wider than the one
//! of the application: what fits here fits there.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::app::{
    ActionView, AdminCategoryView, AdminChannelIntent, AdminChannelView, AdminChannelsView,
    AdminGroupView, AdminIntent, AdminQuestionView, AdminSeeAsIntent, AdminTab, AllChannelsView,
    AppView, ArmTarget, CategoryId, ChannelId, ChannelKindView, ConfirmView, EditTarget, Field,
    GearView, Intent, LinkHandle, LinkSite, NameView, PencilView, ProfileLink, SelectId,
    SelectView, SettingsPane, SettingsScope,
};
use disvoice_client_core::i18n::Lang;
use disvoice_theme::BuiltIn;
use gpui::{
    AppContext as _, Bounds, Context, Div, Entity, InteractiveElement as _, IntoElement, Modifiers,
    ParentElement as _, Pixels, Render, Styled as _, TestAppContext, VisualTestContext, Window,
    div, px, size,
};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::watch;

use super::admin_settings::settings;
use crate::backdrop::Backdrop;
use crate::chat_list::ChatList;
use crate::intents::Intents;
use crate::keys::{Cancel, ROOT};
use crate::text_input::TextInput;
use crate::theme::{self, Theme};
use crate::views::admin_moves::ListMoves;
use crate::views::admin_panel::{Place, place};
use crate::views::attachments::PictureCache;
use crate::views::select::OpenList;
use crate::views::{Ctx, admin, admin_lists, admin_panel, admin_question, admin_settings};

pub(crate) const LONG: &str =
    "un nom de canal vraiment interminable, bien plus large que la place qui reste";
/// F576: under the threshold, at it, and over it.
pub(super) const WIDTHS: [f32; 5] = [860., 1_139., 1_140., 1_440., 1_750.];

/// What a test shows in the panel, in place of the settings of a channel.
pub(crate) type Part = Rc<dyn Fn(&Ctx) -> Div>;

/// The columns of the page, that of its tabs left empty.
pub(crate) struct Page {
    pub(in super::super) view: AdminChannelsView,
    pub(crate) part: Option<Part>,
    pub(crate) question: Option<AdminQuestionView>,
    refused: Option<String>,
    intents: Intents,
    inputs: Vec<Entity<TextInput>>,
    chat_list: ChatList,
    pub(in super::super) list_moves: ListMoves,
    open_list: OpenList,
    pictures: Entity<PictureCache>,
    backdrop: Entity<Backdrop>,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        self.open_list.window.set(window.viewport_size());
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
            near: &Default::default(),
            thumbnails: &Default::default(),
            queue_scroll: &Default::default(),
            list_moves: &self.list_moves,
            role_moves: &Default::default(),
            backdrop: &self.backdrop,
        };
        let nav = div().flex_none().w(t.size.settings_column).h_full();
        let tab = admin_lists::channels_tab(&self.view, &ctx, cx);
        let list = admin::scrolled(AdminTab::Channels, tab, &t);
        let centre = admin::framed(&t).child(self.list_moves.scrolls(list).size_full());
        let refused = self.refused.as_ref();
        let settings = match &self.part {
            Some(part) => {
                let close = Intent::Admin(AdminIntent::Close);
                let shown =
                    admin_panel::settings("part".into(), (LONG, LONG), close, part(&ctx), &ctx);
                admin_panel::column(Some(shown), "", refused, t.space.md, |all| all, &ctx)
            }
            None => admin_settings::column(&self.view, refused, t.space.md, |all| all, &ctx),
        };
        let question = self.question.as_ref();
        let intents = self.intents.clone();
        div()
            .key_context(ROOT)
            // As the root does.
            .on_action(move |_: &Cancel, _, _| intents.send(Intent::Cancel))
            .size_full()
            .text_size(t.text.md)
            .child(admin::columns(nav, centre, settings, &t))
            .children(question.map(|question| admin_question::window(question, &ctx)))
    }
}

pub(in super::super) fn name() -> NameView {
    let target = EditTarget::for_interface_tests(ChannelId::new(5).unwrap());
    let hint = "Renommer".to_owned();
    NameView {
        text: LONG.into(),
        pencil: Some(PencilView { target, hint }),
        editing: None,
    }
}

pub(in super::super) fn delete() -> ConfirmView {
    let handle = LinkHandle::new("alice").unwrap();
    let site = LinkSite::Github;
    ConfirmView {
        target: ArmTarget::for_interface_tests(ProfileLink { site, handle }),
        armed: true,
        label: "Supprimer".into(),
        question: "Supprimer ?".into(),
        hint: String::new(),
    }
}

pub(in super::super) fn channel(id: u64, kind: ChannelKindView, open: bool) -> AdminChannelView {
    AdminChannelView {
        id: ChannelId::new(id).unwrap(),
        name: name(),
        kind,
        gear: Some(gear(of_channel(id), open)),
        see_as: Some(eye()),
        delete: delete(),
    }
}

pub(super) fn of_channel(id: u64) -> SettingsScope {
    SettingsScope::Channel {
        channel_id: ChannelId::new(id).unwrap(),
    }
}

pub(super) fn of_category() -> SettingsScope {
    SettingsScope::Category {
        category_id: CategoryId::new(1).unwrap(),
    }
}

/// The gear of a place, which has values of its own.
fn gear(scope: SettingsScope, open: bool) -> GearView {
    let action = match open {
        true => AdminChannelIntent::CloseSettings,
        false => AdminChannelIntent::OpenSettings(scope),
    };
    GearView {
        open,
        own: true,
        hint: LONG.into(),
        press: Intent::Admin(AdminIntent::Channels(action)),
    }
}

/// The eye of a row.
pub(super) fn eye() -> ActionView {
    ActionView {
        label: "Voir comme".into(),
        intent: Intent::Admin(AdminIntent::SeeAs(AdminSeeAsIntent::Close)),
    }
}

pub(super) fn select(title: &str) -> SelectView {
    SelectView {
        id: SelectId::new(title.to_owned()),
        title: title.into(),
        value: LONG.into(),
        options: Vec::new(),
        open: None,
    }
}

/// A category of two channels, the settings of the second one.
pub(crate) fn view(shown: bool) -> AdminChannelsView {
    AdminChannelsView {
        new_channel: Default::default(),
        new_kind: ChannelKindView::Text,
        new_parent: select("Catégorie du nouveau canal"),
        groups: vec![AdminGroupView {
            category: Some(AdminCategoryView {
                id: CategoryId::new(1).unwrap(),
                name: name(),
                gear: Some(gear(of_category(), false)),
                delete: delete(),
            }),
            channels: vec![
                channel(1, ChannelKindView::Text, false),
                channel(2, ChannelKindView::Voice, shown),
            ],
        }],
        new_category: None,
        all: Some(AllChannelsView {
            name: "Tous les canaux".into(),
            gear: gear(SettingsScope::Server, false),
        }),
        settings: shown.then(|| settings(of_channel(2), SettingsPane::Others)),
        settings_hint: Some("Ouvrez les réglages d'un canal.".into()),
    }
}

pub(crate) type Rig<'a> = (UnboundedReceiver<Intent>, &'a mut VisualTestContext);

/// The page in a window `width` wide, as low as the smallest one.
pub(crate) fn page(cx: &mut TestAppContext, width: f32, view: AdminChannelsView) -> Rig<'_> {
    cx.update(|cx| {
        theme::install(BuiltIn::Dark.theme().unwrap().into(), cx);
        crate::keys::bind(unbounded_channel().0, cx);
    });
    let (sender, sent) = unbounded_channel();
    let intents = Intents::new(sender);
    let screen = Arc::new(AppView::for_interface_tests().expect("a theme"));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let fields = [Field::NewChannel, Field::NewCategory, Field::Rename];
        Page {
            view,
            part: None,
            question: None,
            refused: None,
            inputs: fields
                .map(|field| cx.new(|cx| TextInput::new(field, cx)))
                .into(),
            chat_list: ChatList::new(intents.clone()),
            list_moves: ListMoves::default(),
            open_list: OpenList::new(cx.focus_handle()),
            pictures: PictureCache::new(cx.entity_id(), cx),
            backdrop: cx.new(|cx| Backdrop::new(watch::channel(screen).1, &[], window, cx)),
            intents,
        }
    });
    cx.simulate_resize(size(px(width), px(600.)));
    cx.run_until_parked();
    (sent, cx)
}

/// Where an element was last drawn; the last of its name.
pub(super) fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name).expect(name)
}

pub(super) fn applied(cx: &mut VisualTestContext) -> Rc<Theme> {
    cx.update(|_, cx| theme::current(cx))
}

#[track_caller]
pub(super) fn within(inner: Bounds<Pixels>, outer: Bounds<Pixels>, what: &str) {
    assert!(
        inner.left() >= outer.left() && inner.right() <= outer.right(),
        "{what}: {inner:?} out of {outer:?}"
    );
}

/// F576: 32 % of the window from 1,140, between 400 and 560; over the list
/// under it.
#[gpui::test]
fn the_width_of_the_settings(cx: &mut TestAppContext) {
    let (_, cx) = page(cx, 860., view(false));
    let t = applied(cx);
    let at = |width| place(px(width), &t);
    assert_eq!(at(860.), Place::Over(px(400.)));
    assert_eq!(at(1_139.), Place::Over(px(400.)));
    assert_eq!(at(1_140.), Place::Beside(px(400.)));
    let Place::Beside(middle) = at(1_440.) else {
        panic!("beside");
    };
    assert!((middle - px(460.8)).abs() < px(0.1), "{middle:?}");
    assert_eq!(at(1_750.), Place::Beside(px(560.)));
}

/// F576, F272: at each width, the creation of a channel, the rows and the
/// settings stay whole within their column, however long the names are.
#[gpui::test]
fn nothing_is_cut_at_any_width(cx: &mut TestAppContext) {
    for width in WIDTHS {
        let mut cx = cx.clone();
        let (_, cx) = page(&mut cx, width, view(true));
        let t = applied(cx);
        let window = Bounds {
            origin: Default::default(),
            size: size(px(width), px(600.)),
        };
        let settings = bounds(cx, "settings");
        within(settings, window, "settings");
        assert_eq!(settings.right(), px(width) - t.space.md, "{width}");
        let creation = bounds(cx, "creation");
        within(bounds(cx, "create-channel"), creation, "create");
        // Room for "Nom du canal" at 1,140, where it is the least.
        let field = bounds(cx, "new-channel").size.width;
        assert!(field >= px(110.), "{width}: {field:?}");
        let row = bounds(cx, "place");
        assert_eq!(row.size.width, creation.size.width);
        let commands = bounds(cx, "commands");
        within(commands, row, "commands");
        within(bounds(cx, "gear-channel-2"), commands, "gear");
        within(bounds(cx, "dot-channel-2"), commands, "dot");
        let eye = bounds(cx, "see-as-channel-2");
        within(eye, commands, "eye");
        assert!(
            eye.right() <= bounds(cx, "gear-channel-2").left(),
            "{width}"
        );
        assert!(row.right() - commands.right() < px(1.), "at the right end");
        // « Tous les canaux », then a category: their gears over each other.
        let all = bounds(cx, "all-channels");
        assert!(creation.bottom() <= all.top() && all.bottom() <= row.top());
        let gears = ["gear-server", "gear-category-1", "gear-channel-2"];
        for gear in gears.map(|name| bounds(cx, name)) {
            within(gear, creation, "gear");
        }
        within(bounds(cx, "setting"), settings, "setting");
        within(bounds(cx, "close-settings"), settings, "cross");
        match place(px(width), &t) {
            Place::Beside(_) => assert!(row.right() < settings.left(), "{width}"),
            Place::Over(_) => assert!(row.right() > settings.left(), "{width}"),
        }
    }
}

/// F576: no channel chosen, the column says it where it has its own place;
/// elsewhere the list is alone.
#[gpui::test]
fn without_a_channel_nothing_covers_the_list(cx: &mut TestAppContext) {
    for width in WIDTHS {
        let mut cx = cx.clone();
        let (_, cx) = page(&mut cx, width, view(false));
        assert_eq!(cx.debug_bounds("settings").is_some(), width >= 1_140.);
        assert!(cx.debug_bounds("close-settings").is_none());
    }
}

/// F576: over the list, the settings say what the server refused, which they
/// would hide.
#[gpui::test]
fn a_refusal_is_said_over_the_list(cx: &mut TestAppContext) {
    for (width, moved) in [(860., true), (1_140., false)] {
        let mut cx = cx.clone();
        let (_, cx) = page(&mut cx, width, view(true));
        let before = bounds(cx, "close-settings").top();
        let root = cx.update(|window, _| window.root::<Page>().flatten());
        root.expect("the page").update(cx, |page, cx| {
            page.refused = Some(LONG.into());
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(bounds(cx, "close-settings").top() > before, moved);
        let (cross, settings) = (bounds(cx, "close-settings"), bounds(cx, "settings"));
        within(cross, settings, "cross");
    }
}

/// F583: the gear opens the settings of its row, and closes them when they are
/// open; the cross closes them.
#[gpui::test]
fn the_gear_and_the_cross(cx: &mut TestAppContext) {
    let of = |action| Intent::Admin(AdminIntent::Channels(action));
    let opens = |scope| of(AdminChannelIntent::OpenSettings(scope));
    let close = of(AdminChannelIntent::CloseSettings);
    let cases = [
        (false, "gear-channel-2", opens(of_channel(2))),
        (false, "gear-category-1", opens(of_category())),
        (false, "gear-server", opens(SettingsScope::Server)),
        (true, "gear-channel-2", close.clone()),
        (true, "close-settings", close),
        (false, "see-as-channel-2", eye().intent),
    ];
    for (shown, pressed, expected) in cases {
        let mut cx = cx.clone();
        let (mut sent, cx) = page(&mut cx, 1_440., view(shown));
        let at = bounds(cx, pressed).center();
        cx.simulate_click(at, Modifiers::none());
        // A press elsewhere gives up the trash that waits.
        let mut all = std::iter::from_fn(|| sent.try_recv().ok())
            .filter(|intent| !matches!(intent, Intent::Gesture(_)));
        assert_eq!(all.next(), Some(expected), "{pressed}");
        assert_eq!(all.next(), None);
    }
}

/// F601: whoever manages the channels without being an admin has no gear; the
/// trash stays, whole at the end of the row, and no column is kept for settings.
#[gpui::test]
fn a_channel_without_a_gear(cx: &mut TestAppContext) {
    for width in WIDTHS {
        let mut cx = cx.clone();
        let mut shown = view(false);
        for channel in shown
            .groups
            .iter_mut()
            .flat_map(|group| &mut group.channels)
        {
            (channel.gear, channel.see_as) = (None, None);
        }
        for category in shown
            .groups
            .iter_mut()
            .flat_map(|group| &mut group.category)
        {
            category.gear = None;
        }
        (shown.all, shown.settings_hint) = (None, None);
        let (_, cx) = page(&mut cx, width, shown);
        for gear in ["gear-server", "gear-category-1", "gear-channel-2"] {
            assert!(cx.debug_bounds(gear).is_none(), "{width}: {gear}");
        }
        assert!(cx.debug_bounds("all-channels").is_none(), "{width}");
        assert!(cx.debug_bounds("see-as-channel-2").is_none(), "{width}");
        assert!(cx.debug_bounds("settings").is_none(), "{width}");
        within(bounds(cx, "commands"), bounds(cx, "place"), "commands");
    }
}

/// F580: each kind of row has its commands; a category and a channel have a
/// gear, which Tab reaches like the cross (F572).
#[test]
fn the_rows_and_their_commands() {
    let lists = include_str!("../admin_lists.rs");
    let category = super::section(lists, "fn category_row", "\n}");
    assert!(category.contains("icons::LAYERS") && category.contains(".border_t("));
    assert!(category.contains("view.gear.as_ref().map("));
    let channel = super::section(lists, "fn channel_row", "\n}");
    assert!(channel.contains("channel_sign(") && channel.contains("view.gear.as_ref().map("));
    let row = super::section(lists, "fn place_row", "\n}");
    assert!(row.contains("inline_name(") && row.contains("Look::Trash"));
    assert!(super::section(lists, "fn gear", "\n}").contains("by_tab("));
    let panel = include_str!("../admin_panel.rs");
    assert!(super::section(panel, "fn cross", "\n}").contains("controls::cross("));
    let controls = include_str!("../controls.rs");
    assert!(super::section(controls, "fn cross", "\n}").contains("by_tab("));
}
