//! The "Members" tab really laid out by GPUI, in a window that is never on
//! screen (F584 to F586). The font of the tests is wider than the one of the
//! application: what fits here fits there.

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_client_core::app::{
    ActionView, AdminIntent, AdminMemberIntent, AdminMemberView, AdminMembersView, AdminTab,
    AppView, BanChoice, BanOption, BanView, BannedView, CardTarget, Field, Intent,
    MemberCardIntent, MemberFilterView, MemberGroupView, MemberList, MemberSearchView, Monogram,
    NameView, NamedColor, PillView, PublicKey, RoleId, SelectOptionView, SelectView, ShownMembers,
    UserId,
};
use disvoice_client_core::i18n::Lang;
use disvoice_theme::BuiltIn;
use gpui::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement, Modifiers,
    ParentElement as _, Pixels, Render, Styled as _, TestAppContext, VisualTestContext, Window,
    div, px, size,
};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::watch;

use super::admin_channels::{LONG, delete, eye, name, select};
use crate::backdrop::Backdrop;
use crate::chat_list::ChatList;
use crate::intents::Intents;
use crate::text_input::TextInput;
use crate::theme;
use crate::views::attachments::PictureCache;
use crate::views::select::OpenList;
use crate::views::{Ctx, admin, admin_members};

const WIDTHS: [f32; 4] = [860., 1_140., 1_440., 1_750.];

/// The page on this tab, the column of its tabs left empty.
struct Page {
    view: AdminMembersView,
    intents: Intents,
    inputs: Vec<Entity<TextInput>>,
    chat_list: ChatList,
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
            role_moves: &Default::default(),
            backdrop: &self.backdrop,
        };
        let nav = div().flex_none().w(t.size.settings_column).h_full();
        let tab = admin_members::members_tab(&self.view, &ctx, cx);
        let list = admin::scrolled(AdminTab::Members, tab, &t).size_full();
        let centre = admin::framed(&t).child(list.debug_selector(|| "admin-tab".into()));
        div()
            .size_full()
            .text_size(t.text.md)
            .child(admin::columns(nav, centre, None, &t))
    }
}

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn action(label: &str, action: AdminMemberIntent) -> ActionView {
    ActionView {
        label: label.into(),
        intent: Intent::Admin(AdminIntent::Members(action)),
    }
}

fn ban() -> BanView {
    let option = |choice| BanOption {
        choice,
        label: "Définitivement".into(),
        selected: choice == BanChoice::Custom,
    };
    BanView {
        choices: BanChoice::ALL.map(option).into(),
        custom: Some(Default::default()),
        error: Some("Durée invalide".into()),
    }
}

/// The roles I may give, by the "+".
fn add() -> SelectView {
    let give = AdminMemberIntent::GiveRole(user(1), role(7));
    SelectView {
        value: String::new(),
        options: vec![SelectOptionView {
            label: "Ami".into(),
            chosen: false,
            intent: Ok(Intent::Admin(AdminIntent::Members(give))),
        }],
        ..select("Ajouter un rôle")
    }
}

fn role(id: u64) -> RoleId {
    RoleId::new(id).unwrap()
}

/// What the cross of this role sends.
fn take(id: u64, role_id: u64) -> Intent {
    let action = AdminMemberIntent::TakeRole(user(id), role(role_id));
    Intent::Admin(AdminIntent::Members(action))
}

/// Role `role_id` of member `id`, which I may take away or not.
fn pill(id: u64, role_id: u64, label: &str, mine_to_take: bool) -> PillView {
    PillView {
        id: role(role_id),
        label: label.into(),
        color: NamedColor::Blue,
        remove: mine_to_take.then(|| ("Retirer le rôle".to_owned(), take(id, role_id))),
    }
}

fn filters() -> Vec<MemberFilterView> {
    let filters = [
        ("Tous · 61", ShownMembers::Everyone),
        ("Visiteurs · 12", ShownMembers::Visitors),
    ];
    let filters = filters.map(|(label, filter)| MemberFilterView {
        label: label.into(),
        chosen: filter == ShownMembers::Everyone,
        intent: Intent::Admin(AdminIntent::Members(AdminMemberIntent::Filter(filter))),
    });
    filters.into()
}

/// A member with a long name; their kick waits for its second press.
fn member(id: u64, online: bool) -> AdminMemberView {
    let ban_them = AdminMemberIntent::StartBan(user(id));
    AdminMemberView {
        id: user(id),
        card: CardTarget::for_interface_tests(user(id)),
        name: name(),
        monogram: Monogram::of("alice"),
        photo: None,
        seen: (!online).then(|| "il y a 11 mois".into()),
        me: None,
        // As many roles as it takes to wrap, one of them with a long name.
        roles: vec![
            pill(id, 4, LONG, true),
            pill(id, 5, "Raid", true),
            pill(id, 6, "Modérateur", false),
        ],
        add: Some(add()),
        see_as: Some(eye()),
        kick: online.then(delete),
        start_ban: Some(action("Bannir", ban_them)),
        ban: None,
    }
}

fn group<R>(title: &str, rows: Vec<R>, more: Option<MemberList>) -> MemberGroupView<R> {
    MemberGroupView {
        title: title.into(),
        rows,
        note: None,
        more: more.map(|list| action("Voir plus", AdminMemberIntent::SeeMore(list))),
    }
}

fn key() -> PublicKey {
    PublicKey::from_bytes([7; 32])
}

fn view(online: bool) -> AdminMembersView {
    let banned = BannedView {
        key: key(),
        card: None,
        name: name().text,
        monogram: Monogram::of("bob"),
        photo: None,
        until: "Jusqu'au 31 décembre 2026 à 23:59".into(),
        lift: action("Lever le bannissement", AdminMemberIntent::LiftBan(key())),
    };
    let (here, gone) = if online {
        (vec![member(1, true)], Vec::new())
    } else {
        (Vec::new(), vec![member(1, false)])
    };
    AdminMembersView {
        search: MemberSearchView {
            field: Default::default(),
            clear: Some(action("Vider", AdminMemberIntent::ClearSearch)),
        },
        filters: filters(),
        online: group("En ligne · 1", here, None),
        offline: group("Hors ligne · 60", gone, Some(MemberList::Offline)),
        banned: Some(group("Bannis · 1", vec![banned], None)),
        failed: None,
    }
}

type Rig<'a> = (UnboundedReceiver<Intent>, &'a mut VisualTestContext);

fn page(cx: &mut TestAppContext, width: f32, view: AdminMembersView) -> Rig<'_> {
    cx.update(|cx| {
        theme::install(BuiltIn::Dark.theme().unwrap().into(), cx);
        crate::keys::bind(unbounded_channel().0, cx);
    });
    let (sender, sent) = unbounded_channel();
    let intents = Intents::new(sender);
    let screen = Arc::new(AppView::for_interface_tests().expect("a theme"));
    let (_, cx) = cx.add_window_view(|window, cx| Page {
        view,
        inputs: [Field::AdminMemberQuery, Field::BanDuration, Field::Rename]
            .map(|field| cx.new(|cx| TextInput::new(field, cx)))
            .into(),
        chat_list: ChatList::new(intents.clone()),
        open_list: OpenList::new(cx.focus_handle()),
        pictures: PictureCache::new(cx.entity_id(), cx),
        backdrop: cx.new(|cx| Backdrop::new(watch::channel(screen).1, &[], window, cx)),
        intents,
    });
    cx.simulate_resize(size(px(width), px(600.)));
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

/// F585, F272: at each width a row keeps its commands whole at its right end,
/// however long the nickname is, connected or not.
#[gpui::test]
fn a_row_holds_its_commands(cx: &mut TestAppContext) {
    for (width, online) in WIDTHS.into_iter().flat_map(|w| [(w, true), (w, false)]) {
        let mut cx = cx.clone();
        let (_, cx) = page(&mut cx, width, view(online));
        let row = bounds(cx, "member");
        let commands = bounds(cx, "commands");
        within(row, bounds(cx, "admin-tab"), "row");
        within(commands, row, "commands");
        within(bounds(cx, "ban"), commands, "ban");
        let roles = bounds(cx, "roles");
        within(roles, row, "roles");
        assert!(roles.right() <= commands.left(), "{width}");
        assert!(roles.top() >= row.top() && roles.bottom() <= row.bottom());
        within(bounds(cx, "see-as-member-1"), commands, "eye");
        for pill in ["pill-1-4", "pill-1-5", "pill-1-6", "add-role"] {
            within(bounds(cx, pill), roles, pill);
        }
        assert!(bounds(cx, "pencil").right() <= roles.left(), "{width}");
        assert!(row.right() - commands.right() < px(1.), "at the right end");
        assert!(bounds(cx, "pencil").right() <= commands.left(), "{width}");
        assert_eq!(cx.debug_bounds("question").is_some(), online);
        if online {
            within(bounds(cx, "question"), commands, "question");
        }
        let banned = bounds(cx, "banned");
        let lift = bounds(cx, "lift");
        within(lift, banned, "lift");
        assert!(bounds(cx, "aside").right() <= lift.left(), "{width}");
    }
}

/// F585: the choice of a ban is under the row of its member, as wide.
#[gpui::test]
fn the_ban_opens_under_the_row(cx: &mut TestAppContext) {
    for width in WIDTHS {
        let mut cx = cx.clone();
        let mut shown = view(true);
        shown.online.rows[0].ban = Some(ban());
        let (_, cx) = page(&mut cx, width, shown);
        let (row, choice) = (bounds(cx, "member"), bounds(cx, "ban-choice"));
        assert_eq!(choice.top(), row.bottom(), "{width}");
        within(choice, row, "choice");
        within(row, bounds(cx, "admin-tab"), "row");
        within(bounds(cx, "ban-ends"), choice, "its buttons");
        within(bounds(cx, "ban-duration"), choice, "its field");
        assert!(bounds(cx, "banned").top() >= choice.bottom());
    }
}

/// F601, F616: on the row of someone I may do nothing to, the roles are only
/// read, and nothing is pressed.
#[gpui::test]
fn a_row_without_any_command(cx: &mut TestAppContext) {
    for width in WIDTHS {
        let mut cx = cx.clone();
        let mut shown = view(true);
        let row = &mut shown.online.rows[0];
        row.name = NameView {
            pencil: None,
            ..name()
        };
        row.roles = vec![pill(1, 4, "Admin", false)];
        (row.add, row.see_as, row.kick, row.start_ban) = (None, None, None, None);
        let (_, cx) = page(&mut cx, width, shown);
        within(bounds(cx, "pill-1-4"), bounds(cx, "member"), "its role");
        for absent in ["pill-remove-1-4", "add-role", "commands", "ban", "pencil"] {
            assert!(cx.debug_bounds(absent).is_none(), "{width}: {absent}");
        }
    }
}

/// F585, F587, F616: what a press does: the picture opens the card, "Ban" the
/// choice; a ban is lifted and a role taken away at once; the "+" opens its
/// list.
#[gpui::test]
fn the_presses_of_a_row(cx: &mut TestAppContext) {
    let of = |action| Intent::Admin(AdminIntent::Members(action));
    for (pressed, expected) in [
        ("ban", Some(of(AdminMemberIntent::StartBan(user(1))))),
        ("see-as-member-1", Some(eye().intent)),
        ("lift", Some(of(AdminMemberIntent::LiftBan(key())))),
        ("pill-remove-1-4", Some(take(1, 4))),
        ("pill-remove-1-5", Some(take(1, 5))),
        ("add-role", add().opening()),
        (
            "member-filter-1",
            Some(of(AdminMemberIntent::Filter(ShownMembers::Visitors))),
        ),
        ("photo", None),
    ] {
        let mut cx = cx.clone();
        let (mut sent, cx) = page(&mut cx, 1_440., view(true));
        let at = bounds(cx, pressed).center();
        cx.simulate_click(at, Modifiers::none());
        let mut all = std::iter::from_fn(|| sent.try_recv().ok())
            .filter(|intent| !matches!(intent, Intent::Gesture(_)));
        let first = all.next().expect("something");
        match expected {
            Some(expected) => assert_eq!(first, expected, "{pressed}"),
            None => {
                let card = CardTarget::for_interface_tests(user(1));
                let opened = matches!(
                    first,
                    Intent::MemberCard(MemberCardIntent::Open(target, _)) if target == card
                );
                assert!(opened, "{first:?}");
            }
        }
        assert_eq!(all.next(), None, "{pressed}");
    }
}

/// F572: Tab reaches every button of the tab; the list of the "+" is painted
/// after the rest, and GPUI refuses one such layer inside another.
#[test]
fn the_commands_of_the_tab() {
    let code = include_str!("../admin_members.rs");
    for drawn in [
        "inline_name(",
        "Look::Icon(icons::KICK)",
        "icons::BAN",
        "select_to_add(",
        "cross(\"clear-member-search\", ",
    ] {
        assert!(code.contains(drawn), "{drawn}");
    }
    assert!(super::section(code, "fn button", "\n}").contains("by_tab("));
    assert!(super::section(code, "fn commands", "\n}").contains("by_tab(ban"));
    let choice = super::section(code, "fn ban_choice", "\n}");
    assert_eq!(choice.matches("by_tab(").count(), 3);
    for layer in ["deferred", "floating"] {
        assert!(!code.contains(layer), "{layer}");
    }
}
