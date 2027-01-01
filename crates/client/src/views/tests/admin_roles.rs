//! The "Rôles" tab really laid out by GPUI, in a window that is never on screen
//! (F592, F593, F595): nothing is cut in the narrowest one, a role is dragged
//! by its handle and pushed by the arrows, Escape gives the drag up.

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_client_core::app::{
    AdminIntent, AdminRoleIntent, AdminRoleView, AdminRolesView, AdminTab, AppView, Arrow,
    ChannelId, CheckRowView, CheckState, EditTarget, Field, Intent, NamedColor, RoleHoldersView,
    RoleId, RoleRightsView, RoleSettingsView, RoleSpot,
};
use disvoice_client_core::i18n::Lang;
use disvoice_theme::BuiltIn;
use gpui::{
    AppContext as _, Context, Div, Entity, IntoElement, Modifiers, MouseButton, ParentElement as _,
    Pixels, Point, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px,
    size,
};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::watch;

use super::admin_channels::{LONG, bounds, delete, eye, name, select, within};
use crate::backdrop::Backdrop;
use crate::chat_list::ChatList;
use crate::intents::Intents;
use crate::text_input::TextInput;
use crate::theme;
use crate::views::admin_roles::{self, moves::RoleMoves};
use crate::views::attachments::PictureCache;
use crate::views::select::OpenList;
use crate::views::{Ctx, admin};

/// The narrowest window of the application.
const NARROW: f32 = 860.;
const LEFT: MouseButton = MouseButton::Left;

fn role(id: u64) -> RoleId {
    RoleId::new(id).unwrap()
}

fn row(id: u64, created: bool) -> AdminRoleView {
    let mut name = name();
    // One pencil for each row, for Tab.
    let target = EditTarget::for_interface_tests(ChannelId::new(id).unwrap());
    name.pencil.as_mut().expect("a pencil").target = target;
    AdminRoleView {
        id: role(id),
        name,
        color: NamedColor::Pink,
        under: format!("A aussi les droits de : {LONG}"),
        open: false,
        see_as: Some(eye()),
        delete: created.then(delete),
    }
}

/// Admin, these roles, the visitors and everybody.
fn view(created: &[u64]) -> AdminRolesView {
    AdminRolesView {
        new_name: Default::default(),
        new_color: NamedColor::Turquoise,
        new_colors: select("Couleur"),
        new_parent: select("A aussi les droits de"),
        top: vec![row(1, false)],
        created: created.iter().map(|id| row(*id, true)).collect(),
        bottom: vec![row(2, false), row(3, false)],
        settings: None,
    }
}

fn settings() -> RoleSettingsView {
    let right = |state| CheckRowView {
        label: "Voir les membres et leur écrire".into(),
        color: None,
        state,
    };
    let toggle = || Intent::Admin(AdminIntent::Close);
    RoleSettingsView {
        id: role(10),
        name: LONG.into(),
        under: format!("A aussi les droits de : {LONG}"),
        color: NamedColor::Pink,
        parent: Some(select("A aussi les droits de")),
        rights: RoleRightsView::Boxes(vec![
            right(CheckState::Held(format!("vient de {LONG}"))),
            right(CheckState::Off(toggle())),
        ]),
        holders: RoleHoldersView {
            names: vec![LONG.into()],
            note: Some(LONG.into()),
        },
    }
}

struct Page {
    view: AdminRolesView,
    intents: Intents,
    inputs: Vec<Entity<TextInput>>,
    chat_list: ChatList,
    role_moves: RoleMoves,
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
            list_moves: &Default::default(),
            role_moves: &self.role_moves,
            backdrop: &self.backdrop,
        };
        let nav = div().flex_none().w(t.size.settings_column).h_full();
        let tab = admin_roles::roles_tab(&self.view, &ctx, cx);
        let list = admin::scrolled(AdminTab::Roles, tab, &t);
        let centre = admin::framed(&t).child(self.role_moves.scrolls(list).size_full());
        let settings =
            admin_roles::settings::column(&self.view, None, t.space.md, |all: Div| all, &ctx);
        div()
            .size_full()
            .text_size(t.text.md)
            .child(admin::columns(nav, centre, settings, &t))
    }
}

struct Rig<'a> {
    cx: &'a mut VisualTestContext,
    sent: UnboundedReceiver<Intent>,
    page: Entity<Page>,
}

impl<'a> Rig<'a> {
    fn new(cx: &'a mut TestAppContext, width: f32, view: AdminRolesView) -> Self {
        cx.update(|cx| {
            theme::install(BuiltIn::Dark.theme().unwrap().into(), cx);
            crate::keys::bind(unbounded_channel().0, cx);
        });
        let (sender, sent) = unbounded_channel();
        let intents = Intents::new(sender);
        let screen = Arc::new(AppView::for_interface_tests().expect("a theme"));
        let (page, cx) = cx.add_window_view(|window, cx| Page {
            view,
            inputs: [Field::NewRole, Field::Rename]
                .map(|field| cx.new(|cx| TextInput::new(field, cx)))
                .into(),
            chat_list: ChatList::new(intents.clone()),
            role_moves: RoleMoves::default(),
            open_list: OpenList::new(cx.focus_handle()),
            pictures: PictureCache::new(cx.entity_id(), cx),
            backdrop: cx.new(|cx| Backdrop::new(watch::channel(screen).1, &[], window, cx)),
            intents,
        });
        cx.simulate_resize(size(px(width), px(600.)));
        cx.run_until_parked();
        Self { cx, sent, page }
    }

    fn middle(&mut self, selector: String) -> Point<Pixels> {
        bounds(self.cx, selector.leak()).center()
    }

    fn point_at(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, LEFT, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn lift(&mut self, id: u64) {
        let from = self.middle(format!("handle-{:?}", role(id)));
        self.cx.simulate_mouse_down(from, LEFT, Modifiers::none());
        self.point_at(from + point(px(0.), px(6.)));
        assert_eq!(self.sent(), [act(AdminRoleIntent::Lift)]);
    }

    fn let_go(&mut self, at: Point<Pixels>) -> Vec<Intent> {
        self.point_at(at);
        self.cx.simulate_mouse_up(at, LEFT, Modifiers::none());
        self.sent()
    }

    /// What was sent, but for the trashes given up by a press elsewhere.
    fn sent(&mut self) -> Vec<Intent> {
        let sent = std::iter::from_fn(|| self.sent.try_recv().ok());
        sent.filter(|intent| !matches!(intent, Intent::Gesture(_)))
            .collect()
    }
}

fn act(action: AdminRoleIntent) -> Intent {
    Intent::Admin(AdminIntent::Roles(action))
}

/// F592, F576: at 860 pixels, the creation line, the rows and the settings stay
/// whole, however long the names are.
#[gpui::test]
fn nothing_is_cut_in_the_narrowest_window(cx: &mut TestAppContext) {
    let shown = AdminRolesView {
        settings: Some(settings()),
        ..view(&[10])
    };
    let rig = Rig::new(cx, NARROW, shown);
    let creation = bounds(rig.cx, "role-creation");
    for part in [
        "new-role",
        "new-role-Color",
        "new-role-Parent",
        "create-role",
    ] {
        within(bounds(rig.cx, part), creation, part);
    }
    // Room for « Nom du rôle ».
    let field = bounds(rig.cx, "new-role").size.width;
    assert!(field >= px(110.), "{field:?}");
    for (id, gear, see_as) in [
        ("role-1", "role-settings-1", "see-as-role-1"),
        ("role-10", "role-settings-10", "see-as-role-10"),
        ("role-3", "role-settings-3", "see-as-role-3"),
    ] {
        let row = bounds(rig.cx, id);
        assert_eq!(row.size.width, creation.size.width, "{id}");
        within(bounds(rig.cx, gear), row, gear);
        let eye = bounds(rig.cx, see_as);
        within(eye, row, see_as);
        assert!(eye.right() <= bounds(rig.cx, gear).left(), "{id}");
    }
    let settings = bounds(rig.cx, "settings");
    for part in ["role-parent", "role-holders", "close-settings"] {
        within(bounds(rig.cx, part), settings, part);
    }
}

/// F592: the gear opens the settings of its role, a built-in one included.
#[gpui::test]
fn the_gear_opens_the_settings(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, 1_440., view(&[10]));
    for id in [1, 10, 3] {
        let gear = rig.middle(format!("role-settings-{id}"));
        rig.cx.simulate_click(gear, Modifiers::none());
        let open = act(AdminRoleIntent::OpenSettings(role(id)));
        assert_eq!(rig.sent(), [open]);
    }
}

/// F610: so has every role an eye, a built-in one included; without a right to
/// it, none.
#[gpui::test]
fn the_eye_of_a_role(cx: &mut TestAppContext) {
    let mut shown = view(&[10]);
    shown.bottom[0].see_as = None;
    let mut rig = Rig::new(cx, NARROW, shown);
    for id in [1, 10, 3] {
        let at = rig.middle(format!("see-as-role-{id}"));
        rig.cx.simulate_click(at, Modifiers::none());
        assert_eq!(rig.sent(), [eye().intent]);
    }
    assert!(rig.cx.debug_bounds("see-as-role-2").is_none());
}

/// F595: a role goes on the side of the row where the pointer is; over Admin it
/// is the first of those that move, from the visitors down the last. A
/// built-in one has no handle.
#[gpui::test]
fn a_role_is_dragged_by_its_handle(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, 1_440., view(&[10, 11, 12]));
    for id in [1, 2, 3] {
        let handle: &'static str = format!("handle-{:?}", role(id)).leak();
        assert!(rig.cx.debug_bounds(handle).is_none(), "{id}");
    }
    let below = point(px(0.), px(6.));
    let onto = rig.middle("role-12".into());
    let [admin, visitor, everyone] = ["role-1", "role-2", "role-3"].map(|id| rig.middle(id.into()));
    for (moved, at, spot) in [
        (10, onto - below, RoleSpot::Before(role(12))),
        (10, onto + below, RoleSpot::After(role(12))),
        (12, admin, RoleSpot::First),
        (10, visitor, RoleSpot::Last),
        (10, everyone, RoleSpot::Last),
        (10, everyone + point(px(0.), px(60.)), RoleSpot::Last),
    ] {
        rig.lift(moved);
        let dropped = act(AdminRoleIntent::Drop(role(moved), spot));
        assert_eq!(rig.let_go(at), [dropped], "{moved} {spot:?}");
    }
}

/// F578: Escape gives the drag up before anything else.
#[gpui::test]
fn escape_gives_the_drag_up(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, 1_440., view(&[10, 11]));
    let moves = rig
        .page
        .read_with(rig.cx, |page, _| page.role_moves.clone());
    let onto = rig.middle("role-3".into());
    rig.lift(10);
    rig.point_at(onto);
    assert!(rig.cx.update(|window, cx| moves.give_up(window, cx)));
    assert!(!rig.cx.update(|window, cx| moves.give_up(window, cx)));
    assert_eq!(rig.let_go(onto), []);
    let keys = include_str!("../../root/keyboard.rs");
    let escape = super::section(keys, "_: &Cancel", "Intent::Cancel");
    assert!(escape.contains("if root.role_moves.give_up(window, cx) {"));
}

/// F595: Tab reaches the handle, ↑ and ↓ move its role, other keys do not.
#[gpui::test]
fn the_arrows_push_the_role_of_the_handle(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, 1_440., view(&[10]));
    let push = |arrow| act(AdminRoleIntent::Push(role(10), arrow));
    let reached = (0..12).any(|_| {
        rig.cx.update(|window, _| window.focus_next());
        rig.cx.run_until_parked();
        rig.cx.simulate_keystrokes("up");
        rig.sent() == [push(Arrow::Up)]
    });
    assert!(reached, "by Tab");
    rig.cx.simulate_keystrokes("down shift-down left");
    assert_eq!(rig.sent(), [push(Arrow::Down)]);
}
