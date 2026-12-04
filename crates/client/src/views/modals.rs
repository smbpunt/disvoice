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
    SharedString, Styled as _, div, px, rgb, rgba,
};

use super::widgets::{ButtonKind, button, caption, error_text};
use super::{Ctx, admin, identity, settings};
use crate::theme;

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
        .bg(rgba(theme::OVERLAY))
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
pub(crate) fn card(title: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .w(px(460.))
        .p_6()
        .rounded_lg()
        .bg(rgb(theme::CHAT_BG))
        .text_color(rgb(theme::TEXT))
        .child(div().text_lg().child(SharedString::from(title.to_owned())))
}

/// Champ et son libellé, avec l'erreur éventuelle.
pub(crate) fn labeled(label: &str, input: AnyElement, error: Option<&String>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(caption(label.to_uppercase()))
        .child(input)
        .children(error_text(error))
}

/// Rangée de boutons, à droite.
pub(crate) fn buttons() -> Div {
    div().flex().justify_end().gap_2().mt_2()
}

fn add_server(form: &AddServerView, ctx: &Ctx, cx: &App) -> Div {
    let confirm = (!form.busy).then(|| ctx.intents.on_click(Intent::ConfirmAddServer));
    let label = if form.busy { "Connexion…" } else { "Ajouter" };
    card("Ajouter un serveur")
        .children(error_text(form.error.as_ref()))
        .child(
            div()
                .flex()
                .gap_2()
                .child(div().flex_1().child(labeled(
                    "Hôte",
                    ctx.input(Field::Host, cx),
                    form.host_error.as_ref(),
                )))
                .child(div().w(px(110.)).child(labeled(
                    "Port",
                    ctx.input(Field::Port, cx),
                    form.port_error.as_ref(),
                ))),
        )
        .child(labeled(
            "Pseudo",
            ctx.input(Field::Nickname, cx),
            form.nickname_error.as_ref(),
        ))
        .child(labeled(
            "Mot de passe du serveur (si besoin)",
            ctx.input(Field::Password, cx),
            form.password_error.as_ref(),
        ))
        .children(form.invite.as_ref().map(|invite| {
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(fingerprint_line(
                    "Serveur du lien d'invitation",
                    &invite.server,
                ))
                .child(fingerprint_line(
                    "Empreinte du lien d'invitation",
                    &invite.fingerprint,
                ))
        }))
        .child(
            buttons()
                .child(button(
                    "cancel-add",
                    "Annuler",
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                ))
                .child(button("confirm-add", label, ButtonKind::Primary, confirm)),
        )
}

fn fingerprint(alert: &FingerprintView, ctx: &Ctx) -> Div {
    card("Attention : le certificat du serveur a changé")
        .child(
            div()
                .text_sm()
                .whitespace_normal()
                .child(SharedString::from(format!(
                    "Le certificat présenté par {} n'est pas celui mémorisé à la première \
                 connexion. Le serveur a peut-être été réinstallé, ou quelqu'un se fait \
                 passer pour lui. Vérifiez l'empreinte auprès de l'admin du serveur \
                 (elle est affichée dans ses logs) avant de lui faire confiance.",
                    alert.address
                ))),
        )
        .child(fingerprint_line("Empreinte mémorisée", &alert.expected))
        .child(fingerprint_line("Empreinte présentée", &alert.presented))
        .child(
            buttons()
                .child(button(
                    "reject-certificate",
                    "Refuser",
                    ButtonKind::Primary,
                    Some(ctx.intents.on_click(Intent::RejectCertificate)),
                ))
                .child(button(
                    "trust-certificate",
                    "Faire confiance au nouveau certificat",
                    ButtonKind::Danger,
                    Some(ctx.intents.on_click(Intent::TrustCertificate)),
                )),
        )
}

/// Lien d'invitation dont l'empreinte contredit celle déjà mémorisée
/// (F107) : l'empreinte connue est gardée, le lien n'a rien changé.
fn invite_mismatch(alert: &FingerprintView, ctx: &Ctx) -> Div {
    card("Attention : le lien d'invitation ne correspond pas")
        .child(
            div()
                .text_sm()
                .whitespace_normal()
                .child(SharedString::from(format!(
                    "Le lien d'invitation pour {} porte une autre empreinte que celle \
                 mémorisée pour ce serveur. Le lien est peut-être ancien, ou falsifié. \
                 L'empreinte mémorisée est gardée ; vérifiez auprès de l'admin du \
                 serveur.",
                    alert.address
                ))),
        )
        .child(fingerprint_line("Empreinte mémorisée", &alert.expected))
        .child(fingerprint_line("Empreinte du lien", &alert.presented))
        .child(buttons().child(button(
            "keep-fingerprint",
            "Garder l'empreinte mémorisée",
            ButtonKind::Primary,
            Some(ctx.intents.on_click(Intent::Cancel)),
        )))
}

fn fingerprint_line(label: &str, value: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(caption(label.to_uppercase()))
        .child(
            div()
                .p_2()
                .rounded_md()
                .bg(rgb(theme::INPUT_BG))
                .text_sm()
                .font_family("Menlo")
                .whitespace_normal()
                .child(SharedString::from(value.to_owned())),
        )
}

fn password(prompt: &PasswordView, ctx: &Ctx, cx: &App) -> Div {
    card("Mot de passe du serveur")
        .child(caption(prompt.address.clone()))
        .child(
            div()
                .text_sm()
                .whitespace_normal()
                .child(SharedString::from(prompt.reason.clone())),
        )
        .child(labeled(
            "Mot de passe",
            ctx.input(Field::PromptPassword, cx),
            prompt.error.as_ref(),
        ))
        .child(
            buttons()
                .child(button(
                    "cancel-password",
                    "Plus tard",
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                ))
                .child(button(
                    "confirm-password",
                    "Se connecter",
                    ButtonKind::Primary,
                    Some(ctx.intents.on_click(Intent::ConfirmPassword)),
                )),
        )
}

/// Confirmation avant de retirer un serveur (F70).
fn remove_server(confirm: &RemoveServerView, ctx: &Ctx) -> Div {
    card("Retirer le serveur")
        .child(
            div()
                .text_sm()
                .whitespace_normal()
                .child(SharedString::from(confirm.question.clone())),
        )
        .child(
            buttons()
                .child(button(
                    "cancel-remove",
                    "Annuler",
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                ))
                .child(button(
                    "confirm-remove",
                    "Retirer",
                    ButtonKind::Danger,
                    Some(ctx.intents.on_click(Intent::ConfirmRemoveServer)),
                )),
        )
}
