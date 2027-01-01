//! "Rôles" tab (F592 to F595) of the administration page: the line that creates
//! a role, then the roles, the highest first. Admin stays over those that move,
//! the visitors and everybody under them. The settings of a role are beside
//! ([`settings`]).

pub(crate) mod moves;
pub(super) mod settings;

use disvoice_client_core::app::{AdminIntent, AdminRoleIntent, AdminRoleView, AdminRolesView};
use disvoice_client_core::app::{Field, Intent};
use disvoice_client_core::i18n::{AdminLabel, CommonLabel, RolesLabel};
use gpui::{
    App, Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::admin_lists::row;
use super::admin_see_as::eye;
use super::controls::{by_tab, chip, tool_button};
use super::role_pill::dot;
use super::select::select_in_row;
use super::widgets::{Ground, Look, caption, confirm, inline_name};
use crate::icons;
use moves::Drops;

fn act(action: AdminRoleIntent) -> Intent {
    Intent::Admin(AdminIntent::Roles(action))
}

/// The creation of a role, then the list.
pub(crate) fn roles_tab(view: &AdminRolesView, ctx: &Ctx, cx: &App) -> Div {
    let gap = ctx.theme.space.x2l;
    let drops = Drops::new(view, ctx, cx);
    let fixed = |roles: &[AdminRoleView]| {
        let rows = roles.iter().map(|role| role_row(role, None, ctx, cx));
        div().flex().flex_col().children(rows)
    };
    let created = view.created.iter().enumerate().map(|(rank, role)| {
        let row = role_row(role, Some(rank), ctx, cx);
        drops.on_row(ctx.role_moves.in_sight(row, role.id, rank), role.id)
    });
    let above = div()
        .flex()
        .flex_col()
        .gap(gap)
        .child(new_role(view, ctx, cx))
        .child(fixed(&view.top));
    div()
        .flex()
        .flex_col()
        .min_h_full()
        .child(drops.over_the_list(above))
        .children(created)
        // Down to the bottom of the page: a role let go there is the last one.
        .child(drops.under_the_list(fixed(&view.bottom).flex_grow()))
}

/// Name, colour and parent of a role to create, on one line (F592); the two
/// choices under what they are.
fn new_role(view: &AdminRolesView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let field = div()
        .debug_selector(|| "new-role".into())
        .flex_1()
        .min_w_0()
        .child(ctx.input(Field::NewRole, cx));
    let color = div()
        .flex()
        .items_center()
        .gap(t.space.sm)
        .child(dot(t.color.named(view.new_color), t))
        .child(select_in_row(&view.new_colors, ctx).w(t.size.admin_new_color));
    // A long name of role ends with an ellipsis.
    let parent = select_in_row(&view.new_parent, ctx).w(t.size.admin_new_parent);
    let create = ctx.intents.on_click(act(AdminRoleIntent::Create));
    let button = chip(
        "create-role",
        CommonLabel::Create.text(ctx.lang),
        true,
        Some(create),
        t,
    );
    div()
        .debug_selector(|| "role-creation".into())
        .flex()
        .items_end()
        .gap(t.space.md)
        .child(field)
        .child(titled(RolesLabel::Color, color, ctx))
        .child(titled(RolesLabel::Parent, parent, ctx))
        .child(button.debug_selector(|| "create-role".into()).flex_none())
}

fn titled(title: RolesLabel, choice: Div, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .debug_selector(move || format!("new-role-{title:?}"))
        .flex()
        .flex_col()
        .flex_none()
        .gap(t.space.xs)
        .child(caption(title.text(ctx.lang), t).truncate())
        .child(choice)
}

/// A role: its handle if it moves, its colour, its name over whose rights it
/// has too, its eye, its gear, then its trash. `rank`: its place among those that
/// move.
fn role_row(view: &AdminRoleView, rank: Option<usize>, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let name = div()
        .truncate()
        .text_size(t.text.md)
        .child(SharedString::from(view.name.text.clone()));
    let field = ctx.input(Field::Rename, cx);
    let name = inline_name(name, &view.name, field, Ground::Page, ctx.intents, t);
    let texts = div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(name)
        .child(caption(view.under.clone(), t).truncate());
    let (see_as, delete) = (view.see_as.as_ref(), view.delete.as_ref());
    let commands = div()
        .debug_selector(|| "role-commands".into())
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.xs)
        .children(see_as.map(|see_as| eye(&format!("role-{}", view.id), see_as, ctx)))
        .child(gear(view, ctx))
        .children(delete.map(|delete| confirm(delete, Look::Trash, ctx.intents, t)));
    let id = view.id;
    let line = row(ctx).debug_selector(move || format!("role-{id}"));
    let line = match rank {
        Some(rank) => line.child(moves::handle(id, &view.name.text, rank, ctx)),
        // The room of a handle: the names stay aligned.
        None => line.child(div().flex_none().w(handle_width(ctx))),
    };
    line.child(dot(t.color.named(view.color), t))
        .child(texts)
        .child(div().flex_1())
        .child(commands)
}

fn handle_width(ctx: &Ctx) -> gpui::Pixels {
    let t = ctx.theme;
    t.size.icon_sm + (t.space.xs + t.size.border) * 2.
}

/// Opens the settings of the role, or closes them when they are.
fn gear(view: &AdminRoleView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let (action, label, ground) = if view.open {
        let close = AdminLabel::CloseSettings.text(ctx.lang);
        (AdminRoleIntent::CloseSettings, close, t.color.selected)
    } else {
        let open = RolesLabel::Settings.text(ctx.lang);
        let action = AdminRoleIntent::OpenSettings(view.id);
        (action, open, t.color.transparent)
    };
    let id = format!("role-settings-{}", view.id);
    let selector = id.clone();
    let button = tool_button(SharedString::from(id), icons::SETTINGS, label, t)
        .debug_selector(move || selector)
        .border(t.size.border)
        .border_color(t.color.transparent)
        .bg(ground);
    by_tab(button.on_click(ctx.intents.on_click(act(action))), t)
}
