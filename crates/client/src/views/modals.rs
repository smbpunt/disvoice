//! Windows over the screen: adding a server (F01), fingerprint
//! alert (SSH-style), password asked again (F66), removing a
//! server (F70), invitation link contradicted by the known fingerprint
//! (F107), the warning before opening the link of a preview (F387), the
//! agreement of the YouTube videos (F531), and
//! the panels (settings page, administration, admin token); the card of
//! a member (F306) and that of the music (F527) float near the click.

use disvoice_client_core::app::{
    AddServerView, Field, FingerprintView, Intent, ModalView, PasswordView, RemoveServerView,
};
use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, Styled as _, div,
};

use disvoice_client_core::i18n::{CommonLabel, DialogLabel, ServersLabel, ServersText};

use super::widgets::{ButtonKind, button, capitals, caption, error_text, raised, title_text};
use super::{
    Ctx, admin, groups, link_warning, member_card, music_card, profile, server_photo, settings,
    watch_notice,
};
use crate::theme::Theme;

/// Scrim over the whole window and centered card; the settings page takes
/// the whole window. A click on the scrim is reported to the model, which
/// decides whether to close (F68, F69).
pub(crate) fn render(modal: &ModalView, ctx: &Ctx, cx: &App) -> AnyElement {
    let card = match modal {
        ModalView::AddServer(form) => add_server(form, ctx, cx),
        ModalView::Fingerprint(alert) => fingerprint(alert, ctx),
        ModalView::InviteMismatch(alert) => invite_mismatch(alert, ctx),
        ModalView::Password(prompt) => password(prompt, ctx, cx),
        ModalView::RemoveServer(confirm) => remove_server(confirm, ctx),
        ModalView::Settings(view) => return settings::page(view, ctx, cx),
        ModalView::Admin(view) => admin::render(view, ctx, cx),
        ModalView::AdminToken(view) => profile::token(view, ctx, cx),
        ModalView::MemberCard(view) => return member_card::render(view, ctx, cx),
        ModalView::MusicCard(view) => return music_card::floating(view, ctx),
        ModalView::MemberPicker(view) => groups::picker(view, ctx, cx),
        ModalView::GroupName(view) => groups::name(view, ctx, cx),
        ModalView::LeaveGroup(view) => groups::leave(view, ctx),
        ModalView::RemoveParticipant(view) => groups::remove_participant(view, ctx),
        ModalView::ServerPhoto(view) => server_photo::render(view, ctx),
        ModalView::OpenLink(view) => link_warning::dialog(view, ctx),
        ModalView::WatchAgreement(view) => watch_notice::dialog(view, ctx),
    };
    let intents = ctx.intents.clone();
    div()
        .id("modal")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(ctx.theme.color.overlay)
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, _, _| {
            intents.send(Intent::DismissOutside);
        })
        .child(
            // A click in the card does not reach the scrim.
            div()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(card),
        )
        .into_any_element()
}

/// Centered card, with its title.
pub(crate) fn card(title: &str, t: &Theme) -> Div {
    raised(t)
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .w(t.size.dialog)
        .p(t.space.x4l)
        .text_color(t.color.text)
        .child(title_text(t.text.xl, t).child(SharedString::from(title.to_owned())))
}

/// Field and its label, with the possible error.
pub(crate) fn labeled(label: &str, input: AnyElement, error: Option<&String>, t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(capitals(label, t))
        .child(input)
        .children(error_text(error, t))
}

/// Text to confirm and its buttons, framed: the buttons stay beside the
/// text while it keeps its least width there, and go under it otherwise;
/// the text wraps, even inside a long name, and never leaves the frame
/// (F272).
pub(crate) fn confirmation(text: &str, actions: Div, t: &Theme) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(t.space.md)
        .p(t.space.lg)
        .rounded(t.radius.lg)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .child(
            div()
                .flex_grow()
                .min_w(t.size.admin_text_min)
                .text_size(t.text.sm)
                .whitespace_normal()
                .child(SharedString::from(text.to_owned())),
        )
        .child(actions.flex().flex_shrink_0().ml_auto().gap(t.space.xs))
}

/// Row of buttons, on the right.
pub(crate) fn buttons(t: &Theme) -> Div {
    div().flex().justify_end().gap(t.space.md).mt(t.space.md)
}

/// Explanatory paragraph of a window.
pub(crate) fn paragraph(text: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .text_size(t.text.sm)
        .text_color(t.color.secondary)
        .whitespace_normal()
        .child(text.into())
}

fn add_server(form: &AddServerView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let confirm = (!form.busy).then(|| ctx.intents.on_click(Intent::ConfirmAddServer));
    let label = if form.busy {
        DialogLabel::Connecting
    } else {
        DialogLabel::Add
    };
    card(ServersLabel::AddServer.text(ctx.lang), t)
        .children(error_text(form.error.as_ref(), t))
        .child(address_fields(form, ctx, cx))
        .child(labeled(
            DialogLabel::Nickname.text(ctx.lang),
            ctx.input(Field::Nickname, cx),
            form.nickname_error.as_ref(),
            t,
        ))
        .child(labeled(
            DialogLabel::OptionalPassword.text(ctx.lang),
            ctx.input(Field::Password, cx),
            form.password_error.as_ref(),
            t,
        ))
        .children(
            form.invite
                .as_ref()
                .map(|invite| invite_lines(&invite.server, &invite.fingerprint, ctx)),
        )
        .child(
            buttons(t)
                .child(button(
                    "cancel-add",
                    CommonLabel::Cancel.text(ctx.lang),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                    t,
                ))
                .child(button(
                    "confirm-add",
                    label.text(ctx.lang),
                    ButtonKind::Primary,
                    confirm,
                    t,
                )),
        )
}

/// Address and port, on one line.
fn address_fields(form: &AddServerView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .gap(t.space.md)
        .child(div().flex_1().child(labeled(
            DialogLabel::Host.text(ctx.lang),
            ctx.input(Field::Host, cx),
            form.host_error.as_ref(),
            t,
        )))
        .child(div().w(t.size.port_field).child(labeled(
            DialogLabel::Port.text(ctx.lang),
            ctx.input(Field::Port, cx),
            form.port_error.as_ref(),
            t,
        )))
}

/// Server and fingerprint given by an invitation link (F105).
fn invite_lines(server: &str, fingerprint: &str, ctx: &Ctx) -> Div {
    let (t, lang) = (ctx.theme, ctx.lang);
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(fingerprint_line(
            DialogLabel::InviteServer.text(lang),
            server,
            t,
        ))
        .child(fingerprint_line(
            DialogLabel::InviteFingerprint.text(lang),
            fingerprint,
            t,
        ))
}

fn fingerprint(alert: &FingerprintView, ctx: &Ctx) -> Div {
    let (t, lang) = (ctx.theme, ctx.lang);
    card(DialogLabel::CertificateChanged.text(lang), t)
        .child(paragraph(
            ServersText::CertificateChanged(alert.address.clone()).text(lang),
            t,
        ))
        .child(fingerprint_line(
            DialogLabel::StoredFingerprint.text(lang),
            &alert.expected,
            t,
        ))
        .child(fingerprint_line(
            DialogLabel::PresentedFingerprint.text(lang),
            &alert.presented,
            t,
        ))
        .child(
            buttons(t)
                .child(button(
                    "reject-certificate",
                    DialogLabel::Reject.text(lang),
                    ButtonKind::Primary,
                    Some(ctx.intents.on_click(Intent::RejectCertificate)),
                    t,
                ))
                .child(button(
                    "trust-certificate",
                    DialogLabel::TrustCertificate.text(lang),
                    ButtonKind::Danger,
                    Some(ctx.intents.on_click(Intent::TrustCertificate)),
                    t,
                )),
        )
}

/// Invitation link whose fingerprint contradicts the one already stored
/// (F107): the known fingerprint is kept, the link changed nothing.
fn invite_mismatch(alert: &FingerprintView, ctx: &Ctx) -> Div {
    let (t, lang) = (ctx.theme, ctx.lang);
    card(DialogLabel::InviteMismatch.text(lang), t)
        .child(paragraph(
            ServersText::InviteMismatch(alert.address.clone()).text(lang),
            t,
        ))
        .child(fingerprint_line(
            DialogLabel::StoredFingerprint.text(lang),
            &alert.expected,
            t,
        ))
        .child(fingerprint_line(
            DialogLabel::LinkFingerprint.text(lang),
            &alert.presented,
            t,
        ))
        .child(buttons(t).child(button(
            "keep-fingerprint",
            DialogLabel::KeepFingerprint.text(lang),
            ButtonKind::Primary,
            Some(ctx.intents.on_click(Intent::Cancel)),
            t,
        )))
}

/// Fingerprint (or address) in monospace font, under its label.
fn fingerprint_line(label: &str, value: &str, t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(capitals(label, t))
        .child(
            div()
                .p(t.space.md)
                .rounded(t.radius.md)
                .border(t.size.border)
                .border_color(t.color.border)
                .bg(t.color.field)
                .text_size(t.text.sm)
                .font_family(t.font.mono)
                .whitespace_normal()
                .child(SharedString::from(value.to_owned())),
        )
}

fn password(prompt: &PasswordView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    card(DialogLabel::PasswordTitle.text(ctx.lang), t)
        .child(caption(prompt.address.clone(), t))
        .child(paragraph(prompt.reason.clone(), t))
        .child(labeled(
            DialogLabel::Password.text(ctx.lang),
            ctx.input(Field::PromptPassword, cx),
            prompt.error.as_ref(),
            t,
        ))
        .child(
            buttons(t)
                .child(button(
                    "cancel-password",
                    DialogLabel::Later.text(ctx.lang),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                    t,
                ))
                .child(button(
                    "confirm-password",
                    DialogLabel::SignIn.text(ctx.lang),
                    ButtonKind::Primary,
                    Some(ctx.intents.on_click(Intent::ConfirmPassword)),
                    t,
                )),
        )
}

/// Confirmation before removing a server (F70).
fn remove_server(confirm: &RemoveServerView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    card(DialogLabel::RemoveServerTitle.text(ctx.lang), t)
        .child(paragraph(confirm.question.clone(), t))
        .child(
            buttons(t)
                .child(button(
                    "cancel-remove",
                    CommonLabel::Cancel.text(ctx.lang),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                    t,
                ))
                .child(button(
                    "confirm-remove",
                    CommonLabel::Remove.text(ctx.lang),
                    ButtonKind::Danger,
                    Some(ctx.intents.on_click(Intent::ConfirmRemoveServer)),
                    t,
                )),
        )
}
