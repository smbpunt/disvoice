//! "Link previews" tab of the administration menu (F398 to F400): what the
//! server contacts when they are enabled, the switch, then the allowed and
//! the blocked domains, each with its field, "Add" and "Remove". The model
//! reads the domains typed; the server judges them.

use disvoice_client_core::app::{AdminView, DomainListView, DomainRowView, PreviewSettingsView};
use gpui::{App, Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::chip;
use super::widgets::{capitals, caption, error_text, section_label};

/// Body of the tab.
pub(crate) fn previews_tab(admin: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let Some(previews) = admin.link_previews.as_ref() else {
        return div();
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.lg)
        .child(
            div()
                .text_size(t.text.sm)
                .whitespace_normal()
                .child(SharedString::from(previews.contacts.clone())),
        )
        .children(
            previews
                .reading
                .as_ref()
                .map(|text| caption(text.clone(), t)),
        )
        .children(error_text(previews.error.as_ref(), t))
        .children(
            previews
                .settings
                .as_ref()
                .map(|settings| settings_part(settings, ctx, cx)),
        )
}

/// The switch and the two lists.
fn settings_part(settings: &PreviewSettingsView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(t.space.md)
                .child(capitals(&settings.state, t))
                .child(chip(
                    "link-previews-toggle",
                    settings.toggle.label.clone(),
                    false,
                    Some(ctx.intents.on_click(settings.toggle.intent.clone())),
                    t,
                )),
        )
        .children(settings.lists.iter().map(|list| list_part(list, ctx, cx)))
}

/// A list: title and count, what it does, its domains, then the field and
/// "Add", or the cap reached.
fn list_part(list: &DomainListView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let key = format!("{:?}", list.list);
    let rows = list.domains.iter().enumerate();
    let rows = rows.map(|(rank, row)| domain_row(row, format!("preview-domain-{key}-{rank}"), ctx));
    let add = list.add.as_ref().map(|add| {
        div()
            .flex()
            .items_center()
            .gap(t.space.sm)
            .child(div().flex_1().child(ctx.input(list.input, cx)))
            .child(chip(
                SharedString::from(format!("preview-domain-add-{key}")),
                add.label.clone(),
                false,
                Some(ctx.intents.on_click(add.intent.clone())),
                t,
            ))
    });
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(
            div()
                .flex()
                .justify_between()
                .gap(t.space.md)
                .child(section_label(&list.title, t))
                .child(caption(list.count.clone(), t)),
        )
        .child(caption(list.hint.clone(), t).whitespace_normal())
        .children(list.empty.as_ref().map(|text| caption(text.clone(), t)))
        .children(rows)
        .children(add)
        .children(list.full.as_ref().map(|text| caption(text.clone(), t)))
}

/// A domain of a list and its "Remove".
fn domain_row(row: &DomainRowView, id: String, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(t.text.sm)
                .child(SharedString::from(row.name.clone())),
        )
        .child(chip(
            SharedString::from(id),
            row.remove.label.clone(),
            false,
            Some(ctx.intents.on_click(row.remove.intent.clone())),
            t,
        ))
}
