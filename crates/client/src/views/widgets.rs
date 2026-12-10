//! Composants communs (F158, F160) : panneau translucide, boutons, lien,
//! pastilles, tuile d'initiales, avatar, titre en deux tons, légende et
//! texte d'erreur. Ils portent tout le style, pris dans le thème ; les
//! vues les assemblent.

use disvoice_client_core::app::{ChannelKindView, ConnectionBadge, Monogram};
use gpui::{
    App, ClickEvent, Corner, Deferred, Div, ElementId, Hsla, InteractiveElement as _,
    MouseDownEvent, ParentElement as _, Pixels, Point, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div, svg,
};

use crate::theme::Theme;

/// Apparence d'un bouton.
#[derive(Clone, Copy)]
pub(crate) enum ButtonKind {
    /// Action principale : bouton plein.
    Primary,
    /// Action secondaire : bouton discret.
    Secondary,
    /// Action risquée.
    Danger,
}

/// Bouton texte ; inactif (atténué) sans gestionnaire de clic.
pub(crate) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    on_click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    t: &Theme,
) -> Stateful<Div> {
    let c = &t.color;
    let (background, text, border) = match kind {
        ButtonKind::Primary => (c.solid, c.on_solid, c.solid),
        ButtonKind::Secondary => (c.field, c.text, c.border_strong),
        ButtonKind::Danger => (c.danger, c.on_danger, c.danger),
    };
    let base = div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .px(t.space.x2l)
        .py(t.space.md)
        .rounded(t.radius.lg)
        .border(t.size.border)
        .border_color(border)
        .bg(background)
        .text_color(text)
        .text_size(t.text.md)
        .font_weight(t.weight.medium)
        .child(label.into());
    clickable(base, on_click, t)
}

/// Clic, curseur et survol d'un bouton ; inactif sans gestionnaire.
pub(crate) fn clickable(
    base: Stateful<Div>,
    on_click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    t: &Theme,
) -> Stateful<Div> {
    let (hover, disabled) = (t.opacity.hover, t.opacity.disabled);
    match on_click {
        Some(handler) => base
            .cursor_pointer()
            .hover(move |style| style.opacity(hover))
            .on_click(handler),
        None => base.opacity(disabled),
    }
}

/// Bouton d'icône carré (micro, casque) ; `alert` le met en rouge (coupé),
/// inactif sans gestionnaire.
pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    icon: &'static str,
    alert: bool,
    on_click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    t: &Theme,
) -> Stateful<Div> {
    let c = &t.color;
    let (background, ink) = if alert {
        (c.danger, c.on_danger)
    } else {
        (c.field, c.text)
    };
    let base = div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .p(t.space.sm)
        .rounded(t.radius.md)
        .border(t.size.border)
        .border_color(if alert { c.danger } else { c.border_strong })
        .bg(background)
        .child(svg().path(icon).size(t.size.icon).text_color(ink));
    clickable(base, on_click, t)
}

/// Fond sous un lien.
#[derive(Clone, Copy)]
pub(crate) enum LinkGround {
    /// Fond, panneau, carte : fonds clairs en clair, sombres en sombre.
    Panel,
    /// Bandeau plein d'erreur.
    Danger,
}

/// Couleur d'un lien au repos et au survol, sur son fond : sur un fond
/// plein, le lien garde l'encre de ce fond.
pub(crate) fn link_colors(ground: LinkGround, t: &Theme) -> (Hsla, Hsla) {
    match ground {
        LinkGround::Panel => (t.color.secondary, t.color.accent_text),
        LinkGround::Danger => (t.color.on_danger, t.color.on_danger),
    }
}

/// Lien discret (actions sur un message, retirer un serveur).
pub(crate) fn link(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    t: &Theme,
) -> Stateful<Div> {
    link_on(id, label, on_click, LinkGround::Panel, t)
}

/// Lien posé sur `ground`.
pub(crate) fn link_on(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ground: LinkGround,
    t: &Theme,
) -> Stateful<Div> {
    let (rest, hover) = link_colors(ground, t);
    div()
        .id(id.into())
        .text_size(t.text.sm)
        .font_weight(t.weight.medium)
        .text_color(rest)
        .underline()
        .cursor_pointer()
        .hover(move |style| style.text_color(hover))
        .child(label.into())
        .on_click(on_click)
}

/// Panneau translucide, arrondi, bordé d'un trait fin, qui flotte au-dessus
/// du fond (F158).
pub(crate) fn panel(t: &Theme) -> Div {
    div()
        .rounded(t.radius.panel)
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.panel)
}

/// Élément qui flotte au-dessus des panneaux : menu, fenêtre bloquante.
pub(crate) fn raised(t: &Theme) -> Div {
    div()
        .rounded(t.radius.panel)
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.raised)
        .shadow(vec![t.shadow.floating.clone()])
}

/// Carte posée dans une page (carte d'un serveur, chiffre du récap).
pub(crate) fn card_surface(t: &Theme) -> Div {
    div()
        .rounded(t.radius.card)
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.card)
        .shadow(vec![t.shadow.card.clone()])
}

/// Pastille de compteur (non-lus).
pub(crate) fn unread_pill(count: &str, t: &Theme) -> Div {
    pill(t.color.solid, t.color.on_solid, t).child(SharedString::from(count.to_owned()))
}

/// Pastille des mentions non lues (F115), distincte des non-lus.
pub(crate) fn mention_pill(count: &str, t: &Theme) -> Div {
    pill(t.color.mention, t.color.on_mention, t).child(SharedString::from(format!("@{count}")))
}

fn pill(background: Hsla, text: Hsla, t: &Theme) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .min_w(t.size.pill)
        .h(t.size.pill)
        .px(t.space.sm)
        .rounded_full()
        .bg(background)
        .text_color(text)
        .text_size(t.text.xs)
        .font_weight(t.weight.semibold)
}

/// Pastille d'état ronde, bordée de la couleur de ce qu'elle recouvre.
pub(crate) fn status_dot(color: Hsla, t: &Theme) -> Div {
    div()
        .size(t.size.dot)
        .rounded_full()
        .border(t.size.border_thick)
        .border_color(t.color.background)
        .bg(color)
}

/// Couleur de la pastille d'état de connexion.
pub(crate) fn badge_color(badge: ConnectionBadge, t: &Theme) -> Hsla {
    match badge {
        ConnectionBadge::Online => t.color.online,
        ConnectionBadge::Connecting | ConnectionBadge::Reconnecting => t.color.pending,
        ConnectionBadge::Offline => t.color.danger,
    }
}

/// Tuile d'initiales d'un serveur (F160) : carré arrondi, fond et encre de
/// sa teinte.
pub(crate) fn monogram_tile(monogram: &Monogram, t: &Theme) -> Div {
    let tint = t.color.tint(monogram.tint);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(t.size.tile)
        .rounded(t.radius.xl)
        .bg(tint.fill)
        .text_color(tint.ink)
        .text_size(t.text.lg)
        .font_weight(t.weight.semibold)
        .child(SharedString::from(monogram.initials.clone()))
}

/// Avatar rond d'une personne (F160) : initiales sur sa teinte.
pub(crate) fn avatar(monogram: &Monogram, diameter: Pixels, text: Pixels, t: &Theme) -> Div {
    let tint = t.color.tint(monogram.tint);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(diameter)
        .rounded_full()
        .bg(tint.fill)
        .text_color(tint.ink)
        .text_size(text)
        .font_weight(t.weight.semibold)
        .child(SharedString::from(monogram.initials.clone()))
}

/// Avatar d'une personne en ligne : sa pastille verte en bas à droite
/// (membres en ligne F183, mon avatar de la barre du haut R2).
pub(crate) fn online_avatar(monogram: &Monogram, diameter: Pixels, text: Pixels, t: &Theme) -> Div {
    div()
        .relative()
        .flex_none()
        .child(avatar(monogram, diameter, text, t))
        .child(
            status_dot(t.color.online, t)
                .absolute()
                .right_0()
                .bottom_0(),
        )
}

/// Anneau d'accent d'épaisseur `width` autour de l'avatar de qui parle
/// (F25), transparent sinon.
pub(crate) fn speaking_ring(speaking: bool, width: Pixels, avatar: Div, t: &Theme) -> Div {
    let ring = if speaking {
        t.color.accent
    } else {
        t.color.transparent
    };
    div()
        .flex_none()
        .rounded_full()
        .border(width)
        .border_color(ring)
        .child(avatar)
}

/// Titre en deux tons (F158) : la première phrase dans la couleur du
/// texte, la seconde atténuée.
pub(crate) fn two_tone(
    first: impl Into<SharedString>,
    second: impl Into<SharedString>,
    size: Pixels,
    t: &Theme,
) -> Div {
    div()
        .flex()
        .flex_col()
        .text_size(size)
        .font_weight(t.weight.semibold)
        .text_color(t.color.text)
        .child(first.into())
        .child(div().text_color(t.color.muted).child(second.into()))
}

/// Titre d'une page ou d'une section.
pub(crate) fn heading(text: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .text_size(t.text.title)
        .font_weight(t.weight.semibold)
        .text_color(t.color.text)
        .child(text.into())
}

/// Texte d'erreur sous un champ ou en tête d'une fenêtre.
pub(crate) fn error_text(text: Option<&String>, t: &Theme) -> Option<Div> {
    text.map(|text| {
        div()
            .text_size(t.text.caption)
            .text_color(t.color.danger_text)
            .child(SharedString::from(text.clone()))
    })
}

/// Signe devant le nom d'un canal : `#` pour le texte, une note pour le
/// vocal.
pub(crate) fn channel_sign(kind: ChannelKindView) -> &'static str {
    match kind {
        ChannelKindView::Text => "#",
        ChannelKindView::Voice => "\u{266a}",
    }
}

/// Petite légende atténuée (libellés de champs, titres de catégories).
pub(crate) fn caption(text: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .text_size(t.text.caption)
        .text_color(t.color.muted)
        .child(text.into())
}

/// Titre de section en capitales (catégories, groupes de réglages).
pub(crate) fn section_label(text: &str, t: &Theme) -> Div {
    caption(text.to_uppercase(), t).font_weight(t.weight.semibold)
}

/// Carte cliquable : main au survol et bordure plus marquée.
pub(crate) fn clickable_card(id: SharedString, t: &Theme) -> Stateful<Div> {
    let hover = t.color.border_strong;
    card_surface(t)
        .id(id)
        .cursor_pointer()
        .hover(move |style| style.border_color(hover))
}

/// Rang de peinture des menus déroulants, au-dessus du reste de la page.
const MENU_LAYER: usize = 1;
/// Rang de peinture des infobulles des réactions (F208), au-dessus des
/// menus.
pub(crate) const TIP_LAYER: usize = 2;

/// Appui qui laisse le focus où il est (barre d'outils, sélecteur
/// d'emojis) : `.on_mouse_down(MouseButton::Left, keep_focus)`.
pub(crate) fn keep_focus(_: &MouseDownEvent, window: &mut Window, _: &mut App) {
    window.prevent_default();
}

/// Menu déroulant (menu du serveur, menu d'un dossier) : peint après la
/// page (`deferred`), à la place que lui donne la mise en page, et qui
/// arrête les clics destinés à ce qu'il couvre.
pub(crate) fn floating_menu(menu: Div) -> Deferred {
    deferred(menu.occlude()).with_priority(MENU_LAYER)
}

/// Menu opened at a point of the window (menu of a message, F226): `corner`
/// of the menu on the point, turned to the other side when it would leave
/// the window, then pushed back inside it; painted after the page, and
/// stops the clicks meant for what it covers.
pub(crate) fn menu_at(menu: Div, at: Point<Pixels>, corner: Corner) -> Deferred {
    deferred(anchored().position(at).anchor(corner).child(menu.occlude())).with_priority(MENU_LAYER)
}
