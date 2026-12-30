//! "Server" tab of the administration menu: name and password of the server,
//! attenuation of the priority speaker (F438), music and videos (F542, F546),
//! limits of the videos (F470, F472, F473).

use disvoice_client_core::app::{
    AdminIntent, AdminServerIntent, AdminServerView, Field, Intent, MusicProgramView,
};
use disvoice_client_core::i18n::AdminLabel;
use gpui::{App, Div, ParentElement as _, Styled as _, div};

use super::Ctx;
use super::admin_video;
use super::modals::{buttons, labeled};
use super::select::select;
use super::widgets::{ButtonKind, button, capitals, caption, error_text, section_label};

/// Server name and password, attenuation of the priority speaker, limits of
/// the videos.
pub(crate) fn server_tab(server: &AdminServerView, ctx: &Ctx, cx: &App) -> Div {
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
            action(AdminIntent::Server(AdminServerIntent::RenameServer)),
            t,
        )))
        .child(password(server, ctx, cx))
        .child(select(&server.attenuation, ctx))
        .child(select(&server.playback, ctx))
        .children(
            server
                .music_program
                .as_ref()
                .map(|view| music_program(view, ctx)),
        )
        .children(
            server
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
fn password(server: &AdminServerView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let action = |action| Some(ctx.intents.on_click(Intent::Admin(action)));
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(capitals(&server.access, t))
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
                    action(AdminIntent::Server(AdminServerIntent::MakePublic)),
                    t,
                ))
                .child(button(
                    "set-password",
                    AdminLabel::SetPassword.text(ctx.lang),
                    ButtonKind::Primary,
                    action(AdminIntent::Server(AdminServerIntent::SetPassword)),
                    t,
                )),
        )
}
