//! Administration page (F40, F575), over the whole window: the column of its
//! tabs ([`super::admin_nav`]), then the tab shown under what the server
//! refuses, what asks for a confirmation and the information banner. The
//! content of each tab is in its own module.

use disvoice_client_core::app::{AdminTab, AdminView, AppView, SeeAsView};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, div,
};

use super::widgets::{caption, error_text, panel};
use super::{
    Ctx, admin_gifs, admin_lists, admin_members, admin_nav, admin_previews, admin_question,
    admin_roles, admin_see_as, admin_server, admin_settings, admin_storage, admin_theme,
    member_card, notice, top_bar, window_controls,
};
use crate::keys::ADMIN_PAGE;
use crate::theme::Theme;
use crate::tooltip::TipSide;

/// The page, and the card of a member (F587) or a question over it.
pub(crate) fn page(admin: &AdminView, view: &AppView, ctx: &Ctx, cx: &App) -> AnyElement {
    let t = ctx.theme;
    let said = view.notice.as_ref();
    let centre = div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .children(said.map(|said| notice::bar(said, TipSide::Below, ctx)))
        .child(tab(admin, ctx, cx).flex_1().min_h_0());
    let (card, question) = (admin.card.as_ref(), admin.question.as_ref());
    let waiting = admin.waiting.is_some();
    let refused = admin.error.as_ref();
    let dim = |all| commands(all, waiting, t);
    let settings = match admin.tab {
        _ if admin.see_as.is_some() => None,
        AdminTab::Channels => admin_settings::column(&admin.channels, refused, top(t), dim, ctx),
        AdminTab::Roles => admin_roles::settings::column(&admin.roles, refused, top(t), dim, ctx),
        AdminTab::Members
        | AdminTab::Server
        | AdminTab::Gifs
        | AdminTab::Storage
        | AdminTab::LinkPreviews
        | AdminTab::Theme => None,
    };
    let nav = admin_nav::column(admin, &view.controls, ctx);
    columns(nav, centre, settings, t)
        .children(card.map(|card| member_card::render(card, ctx, cx)))
        .children(question.map(|question| admin_question::window(question, ctx)))
        .into_any_element()
}

/// Room above the columns. Where the client draws the title bar, its strip goes
/// over the page: it moves the window and carries its buttons (F228).
fn top(t: &Theme) -> Pixels {
    if window_controls::DRAWN {
        top_bar::height(t)
    } else {
        t.space.md
    }
}

/// The columns of the page, side by side: the tabs, the content, and the
/// settings of a channel if they are shown.
pub(super) fn columns(nav: Div, centre: Div, settings: Option<Div>, t: &Theme) -> Div {
    // Without a name: the banner then keeps its own from one page to the other,
    // and GPUI goes on knowing whether the pointer is on it.
    div()
        .key_context(ADMIN_PAGE)
        .absolute()
        .inset_0()
        .flex()
        .gap(t.space.md)
        .px(t.space.md)
        .pb(t.space.md)
        .pt(top(t))
        .bg(t.color.background)
        .text_color(t.color.text)
        .child(nav)
        .child(centre.flex_1().min_w_0().h_full())
        .children(settings)
}

/// The tab shown, or « Voir comme » in its place, which scrolls under what must
/// stay in sight.
fn tab(admin: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let see_as = admin.see_as.as_ref();
    let list = match see_as {
        Some(see_as) => see_as_page(see_as, ctx),
        None => tab_list(admin, ctx, cx),
    };
    let removal = admin.removal.as_ref().filter(|_| see_as.is_none());
    let waiting = admin.waiting.is_some();
    let content = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap(t.space.xl)
        .children(
            error_text(admin.error.as_ref(), t)
                .map(|text| text.whitespace_normal().max_w(t.size.settings_page)),
        )
        .children(
            removal.map(|removal| admin_storage::removal(removal, ctx).max_w(t.size.settings_page)),
        )
        .child(list);
    framed(t)
        .children(admin.waiting.as_ref().map(|text| caption(text.clone(), t)))
        .children(see_as.map(|see_as| admin_see_as::top(see_as, ctx)))
        .child(commands(content, waiting, t))
}

/// « Voir comme », from its top each time it opens.
pub(super) fn see_as_page(view: &SeeAsView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    div()
        .id("admin-see-as")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(
            admin_see_as::body(view, ctx)
                .flex_none()
                .max_w(t.size.settings_page),
        )
}

/// The content of the tab shown, which scrolls.
fn tab_list(admin: &AdminView, ctx: &Ctx, cx: &App) -> Stateful<Div> {
    let t = ctx.theme;
    let body = match admin.tab {
        AdminTab::Channels => admin_lists::channels_tab(&admin.channels, ctx, cx),
        AdminTab::Roles => admin_roles::roles_tab(&admin.roles, ctx, cx),
        AdminTab::Members => admin_members::members_tab(&admin.members, ctx, cx),
        AdminTab::Server => admin_server::server_tab(&admin.server, ctx, cx),
        AdminTab::Gifs => match &admin.gifs {
            Some(gifs) => admin_gifs::gifs_tab(gifs, ctx, cx),
            None => div(),
        },
        AdminTab::Storage => match &admin.storage {
            Some(storage) => admin_storage::storage_tab(storage, ctx, cx),
            None => div(),
        },
        AdminTab::LinkPreviews => admin_previews::previews_tab(admin, ctx, cx),
        AdminTab::Theme => match &admin.theme {
            Some(theme) => admin_theme::theme_tab(theme, ctx, cx),
            None => div(),
        },
    };
    scrolled(admin.tab, body, t)
        .when(admin.tab == AdminTab::Channels, |list| {
            ctx.list_moves.scrolls(list)
        })
        .when(admin.tab == AdminTab::Roles, |list| {
            ctx.role_moves.scrolls(list)
        })
}

/// The panel of the content.
pub(super) fn framed(t: &Theme) -> Div {
    panel(t)
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .px(t.space.x4l)
        .py(t.space.x4l)
}

/// What the page commands, dimmed and out of reach of the mouse while the
/// server is away (F579); it still scrolls.
fn commands(content: Div, waiting: bool, t: &Theme) -> Div {
    let shield = || div().absolute().inset_0().block_mouse_except_scroll();
    content
        .relative()
        .when(waiting, |all| all.opacity(t.opacity.disabled))
        .when(waiting, |all| all.child(shield()))
}

/// The content of a tab, from its top each time it is shown.
pub(super) fn scrolled(shown: AdminTab, body: Div, t: &Theme) -> Stateful<Div> {
    // Flex column, not block: see the settings page, whose text would otherwise
    // be measured without being wrapped.
    div()
        .id(SharedString::from(format!("admin-body-{shown:?}")))
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(match shown {
            // Its grid takes the height left, and scrolls by itself (F588).
            AdminTab::Gifs => body.flex_grow().flex_shrink_0().max_w(t.size.settings_page),
            // Forms: their fields are no wider than in a window.
            AdminTab::Server | AdminTab::LinkPreviews => body.flex_none().max_w(t.size.dialog),
            AdminTab::Channels
            | AdminTab::Roles
            | AdminTab::Members
            | AdminTab::Storage
            | AdminTab::Theme => body.flex_none().max_w(t.size.settings_page),
        })
}
