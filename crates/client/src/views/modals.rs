//! Fenêtres par-dessus l'écran : ajout d'un serveur (F01), alerte
//! d'empreinte (à la SSH), mot de passe redemandé (F66), retrait d'un
//! serveur (F70), lien d'invitation contredit par l'empreinte connue
//! (F107), et les panneaux (page de réglages, administration, jeton
//! admin, fiche d'utilisateur).

use disvoice_client_core::app::{
    AddServerView, Field, FingerprintView, Intent, ModalView, PasswordView, RemoveServerView,
};
use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, Styled as _, div,
};

use disvoice_client_core::i18n::{CommonLabel, DialogLabel, ServersLabel, ServersText};

use super::widgets::{ButtonKind, button, caption, error_text, raised};
use super::{Ctx, admin, identity, settings};
use crate::theme::Theme;

/// Voile sur toute la fenêtre et carte centrée ; la page de réglages prend
/// toute la fenêtre. Un clic sur le voile est signalé au modèle, qui
/// décide de fermer ou non (F68, F69).
pub(crate) fn render(modal: &ModalView, ctx: &Ctx, cx: &App) -> AnyElement {
    let card = match modal {
        ModalView::AddServer(form) => add_server(form, ctx, cx),
        ModalView::Fingerprint(alert) => fingerprint(alert, ctx),
        ModalView::InviteMismatch(alert) => invite_mismatch(alert, ctx),
        ModalView::Password(prompt) => password(prompt, ctx, cx),
        ModalView::RemoveServer(confirm) => remove_server(confirm, ctx),
        ModalView::Settings(view) => return settings::page(view, ctx, cx),
        ModalView::Admin(view) => admin::render(view, ctx, cx),
        ModalView::AdminToken(view) => identity::token(view, ctx, cx),
        ModalView::User(view) => settings::user_card(view, ctx),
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
            // Un clic dans la carte n'atteint pas le voile.
            div()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(card),
        )
        .into_any_element()
}

/// Carte centrée, avec son titre.
pub(crate) fn card(title: &str, t: &Theme) -> Div {
    raised(t)
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .w(t.size.dialog)
        .p(t.space.x4l)
        .text_color(t.color.text)
        .child(
            div()
                .text_size(t.text.xl)
                .font_weight(t.weight.semibold)
                .child(SharedString::from(title.to_owned())),
        )
}

/// Champ et son libellé, avec l'erreur éventuelle.
pub(crate) fn labeled(label: &str, input: AnyElement, error: Option<&String>, t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(caption(label.to_uppercase(), t).font_weight(t.weight.semibold))
        .child(input)
        .children(error_text(error, t))
}

/// Rangée de boutons, à droite.
pub(crate) fn buttons(t: &Theme) -> Div {
    div().flex().justify_end().gap(t.space.md).mt(t.space.md)
}

/// Paragraphe d'explication d'une fenêtre.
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

/// Adresse et port, sur une ligne.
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

/// Serveur et empreinte donnés par un lien d'invitation (F105).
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

/// Lien d'invitation dont l'empreinte contredit celle déjà mémorisée
/// (F107) : l'empreinte connue est gardée, le lien n'a rien changé.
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

/// Empreinte (ou adresse) en police à chasse fixe, sous son libellé.
fn fingerprint_line(label: &str, value: &str, t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(caption(label.to_uppercase(), t).font_weight(t.weight.semibold))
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

/// Confirmation avant de retirer un serveur (F70).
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
