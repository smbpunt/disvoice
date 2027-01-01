//! Settings of a role (F592, F593, F615), in the third column of the "Rôles"
//! tab: its colour, whose rights it has too, its rights and who has it, each
//! choice applied at once.

use disvoice_client_core::app::{
    AdminRoleIntent, AdminRolesView, RoleHoldersView, RoleRightsView, RoleSettingsView,
};
use disvoice_client_core::i18n::RolesLabel;
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, Pixels, SharedString, Styled as _, div,
};

use super::super::check_list::check_rows;
use super::super::color_choice::color_choice;
use super::super::select::select_in_row;
use super::super::widgets::caption;
use super::super::{Ctx, Pen, admin_panel};
use super::act;

/// The column of the settings of a role, `top` under the top of the page.
pub(in super::super) fn column(
    view: &AdminRolesView,
    refused: Option<&String>,
    top: Pixels,
    dim: impl FnOnce(Div) -> Div,
    ctx: &Ctx,
) -> Option<Div> {
    let shown = view.settings.as_ref().map(|settings| role(settings, ctx));
    let empty = RolesLabel::NoRoleChosen.text(ctx.lang);
    admin_panel::column(shown, empty, refused, top, dim, ctx)
}

/// Its name, then its settings, which scroll.
fn role(view: &RoleSettingsView, ctx: &Ctx) -> Div {
    let pen = Pen::from(ctx);
    let color = color_choice(
        "role-color",
        view.color,
        |color| view.pick(color),
        ctx.lang,
        pen,
    );
    let parent = view.parent.as_ref().map(|parent| {
        let parent = select_in_row(parent, ctx).debug_selector(|| "role-parent".into());
        group(RolesLabel::Parent, parent, ctx)
    });
    let rights = match &view.rights {
        RoleRightsView::Boxes(rows) => check_rows("right", rows, pen),
        RoleRightsView::Fixed(why) => said(why, ctx),
    };
    let settings = div()
        .flex()
        .flex_col()
        .gap(ctx.theme.space.x3l)
        .child(group(RolesLabel::Color, color, ctx))
        .children(parent)
        .child(group(RolesLabel::Rights, rights, ctx))
        .child(group(RolesLabel::Holders, holders(&view.holders, ctx), ctx));
    admin_panel::settings(
        format!("settings-of-role-{}", view.id),
        (&view.name, &view.under),
        act(AdminRoleIntent::CloseSettings),
        settings,
        ctx,
    )
}

/// Nicknames one under the other, then what is to know of the list.
fn holders(view: &RoleHoldersView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let names = view.names.iter().map(|name| {
        div()
            .truncate()
            .text_size(t.text.sm)
            .child(SharedString::from(name.clone()))
    });
    div()
        .debug_selector(|| "role-holders".into())
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .children(names)
        .children(view.note.as_ref().map(|note| said(note, ctx)))
}

fn said(text: &str, ctx: &Ctx) -> Div {
    caption(text.to_owned(), ctx.theme).whitespace_normal()
}

/// A title, then what it is about.
fn group(title: RolesLabel, content: Div, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let title = div()
        .text_size(t.text.sm)
        .font_weight(t.weight.semibold)
        .child(title.text(ctx.lang));
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(title)
        .child(content)
}
