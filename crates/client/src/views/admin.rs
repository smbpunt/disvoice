//! Administration menu (F13, F26, F40, F41): tabs, server refusal,
//! confirmation of destructive actions, server name and password.
//! The lists of the "Canaux" and "Membres" tabs are in
//! [`super::admin_lists`] and [`super::admin_members`].

use disvoice_client_core::app::{
    AdminIntent, AdminTab, AdminView, Field, Intent, Step, StorageIntent,
};
use disvoice_client_core::i18n::{
    AdminAction, AdminLabel, AdminText, CommonLabel, GifLabel, LinkPreviewLabel, StorageLabel,
};
use gpui::{
    App, Div, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div,
};

use super::Ctx;
use super::controls::{chip, danger_chip, tab, tab_bar};
use super::modals::{buttons, card, confirmation, labeled};
use super::widgets::{ButtonKind, button, caption, error_text, section_label};
use super::{admin_gifs, admin_lists, admin_members, admin_previews, admin_storage, admin_video};

/// Card of the administration menu.
pub(crate) fn render(admin: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let body = match admin.tab {
        AdminTab::Channels => admin_lists::channels_tab(admin, ctx, cx),
        AdminTab::Members => admin_members::members_tab(admin, ctx, cx),
        AdminTab::Server => server_tab(admin, ctx, cx),
        AdminTab::Gifs => admin_gifs::gifs_tab(admin, ctx, cx),
        AdminTab::Storage => match &admin.storage {
            Some(storage) => admin_storage::storage_tab(storage, ctx, cx),
            None => div(),
        },
        AdminTab::LinkPreviews => admin_previews::previews_tab(admin, ctx, cx),
    };
    card(&AdminText::Title(admin.title.clone()).text(ctx.lang), t)
        .w(t.size.dialog_wide)
        .child(tabs(admin.tab, ctx))
        .children(error_text(admin.error.as_ref(), t))
        .children(admin.confirm.as_ref().map(|text| confirm(text, ctx)))
        .children(
            admin
                .removal
                .as_ref()
                .map(|removal| admin_storage::removal(removal, ctx)),
        )
        .child(
            div()
                .id("admin-body")
                .max_h(t.size.admin_body)
                .overflow_y_scroll()
                .child(body),
        )
        .child(buttons(t).child(button(
            "close-admin",
            CommonLabel::Close.text(ctx.lang),
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(Intent::Cancel)),
            t,
        )))
}

fn tabs(current: AdminTab, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let item = |id: &'static str, label: AdminLabel, shown: AdminTab| {
        tab(
            id,
            label.text(ctx.lang),
            current == shown,
            ctx.intents
                .on_click(Intent::Admin(AdminIntent::ShowTab(shown))),
            t,
        )
    };
    div().flex().child(
        tab_bar(t)
            .child(item(
                "tab-channels",
                AdminLabel::ChannelsTab,
                AdminTab::Channels,
            ))
            .child(item(
                "tab-members",
                AdminLabel::MembersTab,
                AdminTab::Members,
            ))
            .child(item("tab-server", AdminLabel::ServerTab, AdminTab::Server))
            .child(tab(
                "tab-gifs",
                GifLabel::Tab.text(ctx.lang),
                current == AdminTab::Gifs,
                ctx.intents
                    .on_click(Intent::Admin(AdminIntent::ShowTab(AdminTab::Gifs))),
                t,
            ))
            .child(tab(
                "tab-storage",
                StorageLabel::Tab.text(ctx.lang),
                current == AdminTab::Storage,
                ctx.intents.on_click(Intent::Storage(StorageIntent::Open)),
                t,
            ))
            .child(tab(
                "tab-link-previews",
                LinkPreviewLabel::Tab.text(ctx.lang),
                current == AdminTab::LinkPreviews,
                ctx.intents
                    .on_click(Intent::Admin(AdminIntent::ShowTab(AdminTab::LinkPreviews))),
                t,
            )),
    )
}

/// Confirmation before a deletion or a kick.
fn confirm(text: &str, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    confirmation(
        text,
        div()
            .child(chip(
                "cancel-pending",
                CommonLabel::Cancel.text(ctx.lang),
                false,
                Some(ctx.intents.on_click(Intent::Cancel)),
                t,
            ))
            .child(danger_chip(
                "confirm-pending",
                CommonLabel::Confirm.text(ctx.lang),
                ctx.intents.on_click(Intent::Admin(AdminIntent::Confirm)),
                t,
            )),
        t,
    )
}

/// Server name and password, attenuation of the priority speaker, limits of
/// the videos.
fn server_tab(admin: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let action = |action| Some(ctx.intents.on_click(Intent::Admin(action)));
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(labeled(
            AdminLabel::ServerName.text(ctx.lang),
            ctx.input(Field::ServerName, cx),
            None,
            t,
        ))
        .child(buttons(t).child(button(
            "rename-server",
            AdminLabel::RenameServer.text(ctx.lang),
            ButtonKind::Primary,
            action(AdminIntent::RenameServer),
            t,
        )))
        .child(password(admin, ctx, cx))
        .child(attenuation(admin, ctx))
        .children(
            admin
                .video_limits
                .as_ref()
                .map(|limits| admin_video::limits(limits, ctx)),
        )
}

/// Current access to the server, and its password.
fn password(admin: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let action = |action| Some(ctx.intents.on_click(Intent::Admin(action)));
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(caption(admin.access.to_uppercase(), t).font_weight(t.weight.semibold))
        .child(labeled(
            AdminLabel::NewPassword.text(ctx.lang),
            ctx.input(Field::ServerPassword, cx),
            None,
            t,
        ))
        .child(
            buttons(t)
                .child(button(
                    "make-public",
                    AdminLabel::MakePublic.text(ctx.lang),
                    ButtonKind::Secondary,
                    action(AdminIntent::MakePublic),
                    t,
                ))
                .child(button(
                    "set-password",
                    AdminLabel::SetPassword.text(ctx.lang),
                    ButtonKind::Primary,
                    action(AdminIntent::SetPassword),
                    t,
                )),
        )
}

/// Attenuation of the priority speaker, by step (F438).
fn attenuation(admin: &AdminView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let view = &admin.attenuation;
    let label = AdminLabel::Action(AdminAction::PriorityAttenuation);
    let step = |id: &str, sign, enabled, step| {
        let action = AdminIntent::StepAttenuation(step);
        admin_lists::step_chip(id.to_owned(), sign, enabled, action, ctx)
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.md)
        .child(section_label(label.text(ctx.lang), t))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(t.space.xs)
                .child(step("attenuation-lower", "−", view.can_lower, Step::Down))
                .child(caption(view.value.clone(), t))
                .child(step("attenuation-raise", "+", view.can_raise, Step::Up)),
        )
}
