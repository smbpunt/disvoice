//! Administration menu (F13, F26, F40, F41): tabs, server refusal,
//! confirmation of destructive actions, server name and password.
//! The lists of the "Canaux" and "Membres" tabs are in
//! [`super::admin_lists`] and [`super::admin_members`].

use disvoice_client_core::app::{
    AdminIntent, AdminTab, AdminView, Field, Intent, MusicProgramView, StorageIntent,
};
use disvoice_client_core::i18n::{
    AdminLabel, AdminText, CommonLabel, GifLabel, LinkPreviewLabel, ServerThemeLabel, StorageLabel,
};
use gpui::{
    App, Div, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div,
};

use super::Ctx;
use super::controls::{chip, danger_chip, tab, tab_bar};
use super::modals::{buttons, card, confirmation, labeled};
use super::select::select;
use super::widgets::{ButtonKind, button, capitals, caption, error_text, section_label};
use super::{
    admin_gifs, admin_lists, admin_members, admin_previews, admin_storage, admin_theme, admin_video,
};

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
        AdminTab::Theme => match &admin.theme {
            Some(theme) => admin_theme::theme_tab(theme, ctx, cx),
            None => div(),
        },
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
    let item = |id: &'static str, label: &'static str, shown: AdminTab| {
        tab(
            id,
            label,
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
                AdminLabel::ChannelsTab.text(ctx.lang),
                AdminTab::Channels,
            ))
            .child(item(
                "tab-members",
                AdminLabel::MembersTab.text(ctx.lang),
                AdminTab::Members,
            ))
            .child(item(
                "tab-server",
                AdminLabel::ServerTab.text(ctx.lang),
                AdminTab::Server,
            ))
            .child(item(
                "tab-gifs",
                GifLabel::Tab.text(ctx.lang),
                AdminTab::Gifs,
            ))
            .child(tab(
                "tab-storage",
                StorageLabel::Tab.text(ctx.lang),
                current == AdminTab::Storage,
                ctx.intents.on_click(Intent::Storage(StorageIntent::Open)),
                t,
            ))
            .child(item(
                "tab-link-previews",
                LinkPreviewLabel::Tab.text(ctx.lang),
                AdminTab::LinkPreviews,
            ))
            .child(item(
                "tab-theme",
                ServerThemeLabel::Tab.text(ctx.lang),
                AdminTab::Theme,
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
        .child(select(&admin.attenuation, ctx))
        .child(select(&admin.playback, ctx))
        .children(
            admin
                .music_program
                .as_ref()
                .map(|view| music_program(view, ctx)),
        )
        .children(
            admin
                .video_limits
                .as_ref()
                .map(|limits| admin_video::limits(limits, ctx)),
        )
}

/// State of the music program (F546).
fn music_program(view: &MusicProgramView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let lines = view.lines.iter();
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(section_label(&view.title, t))
        .children(lines.map(|line| caption(line.clone(), t).whitespace_normal()))
        .children(error_text(view.fault.as_ref(), t).map(|text| text.whitespace_normal()))
}

/// Current access to the server, and its password.
fn password(admin: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let action = |action| Some(ctx.intents.on_click(Intent::Admin(action)));
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(capitals(&admin.access, t))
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
