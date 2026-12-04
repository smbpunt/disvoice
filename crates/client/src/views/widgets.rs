//! Petits éléments réutilisés : boutons, pastilles, textes d'erreur.

use disvoice_client_core::app::ConnectionBadge;
use gpui::{
    App, ClickEvent, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px, rgb,
};

use crate::theme;

/// Apparence d'un bouton.
#[derive(Clone, Copy)]
pub(crate) enum ButtonKind {
    /// Action principale.
    Primary,
    /// Action secondaire.
    Secondary,
    /// Action risquée.
    Danger,
}

/// Bouton texte ; inactif sans gestionnaire de clic.
pub(crate) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    on_click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
) -> impl IntoElement {
    let background = match kind {
        ButtonKind::Primary => theme::ACCENT,
        ButtonKind::Secondary => theme::HOVER_BG,
        ButtonKind::Danger => theme::DANGER,
    };
    let base = div()
        .id(id.into())
        .px_4()
        .py_2()
        .rounded_md()
        .text_sm()
        .text_color(rgb(0xffffff))
        .bg(rgb(background))
        .child(label.into());
    match on_click {
        Some(handler) => base
            .cursor_pointer()
            .hover(|style| style.opacity(0.85))
            .on_click(handler),
        None => base.opacity(0.5),
    }
}

/// Lien discret (actions sur un message, retirer un serveur).
pub(crate) fn link(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id.into())
        .text_xs()
        .text_color(rgb(theme::MUTED))
        .cursor_pointer()
        .hover(|style| style.text_color(rgb(theme::TEXT)))
        .child(label.into())
        .on_click(on_click)
}

/// Pastille rouge de non-lus.
pub(crate) fn unread_pill(count: &str) -> Div {
    div()
        .px(px(6.))
        .rounded_full()
        .bg(rgb(theme::DANGER))
        .text_color(rgb(0xffffff))
        .text_xs()
        .child(SharedString::from(count.to_owned()))
}

/// Pastille jaune des mentions non lues (F115), distincte des non-lus.
pub(crate) fn mention_pill(count: &str) -> Div {
    div()
        .px(px(6.))
        .rounded_full()
        .bg(rgb(theme::PENDING))
        .text_color(rgb(theme::SERVERS_BG))
        .text_xs()
        .child(SharedString::from(format!("@{count}")))
}

/// Couleur de la pastille d'état de connexion.
pub(crate) fn badge_color(badge: ConnectionBadge) -> u32 {
    match badge {
        ConnectionBadge::Online => theme::ONLINE,
        ConnectionBadge::Connecting | ConnectionBadge::Reconnecting => theme::PENDING,
        ConnectionBadge::Offline => theme::DANGER,
    }
}

/// Texte d'erreur sous un champ ou en tête d'une fenêtre.
pub(crate) fn error_text(text: Option<&String>) -> Option<Div> {
    text.map(|text| {
        div()
            .text_xs()
            .text_color(rgb(theme::DANGER))
            .child(SharedString::from(text.clone()))
    })
}

/// Petit titre en capitales (catégories, libellés de champs).
pub(crate) fn caption(text: impl Into<SharedString>) -> Div {
    div()
        .text_xs()
        .text_color(rgb(theme::MUTED))
        .child(text.into())
}
