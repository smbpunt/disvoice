//! Épinglés (F217 à F219), tels que le modèle les a préparés : bouton de
//! l'en-tête du chat, marque et lignes d'épinglage du fil, liste de la
//! colonne de droite avec l'extrait de chaque épinglé. Rien n'est décidé
//! ici.

use disvoice_client_core::app::{
    ChatView, ExcerptLook, ExcerptPart, HistoryView, Intent, MessageView, PinIntent, PinItemView,
    PinsBody, PinsView,
};
use disvoice_client_core::i18n::{ChatText, PinsLabel};
use gpui::{
    AnyElement, Div, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, TextRun, div, font, svg,
};

use super::Ctx;
use super::message::Painter;
use super::widgets::{caption, clickable, link};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Bouton de l'en-tête du chat (F218) : ouvre la liste des épinglés,
/// teinté de l'accent tant qu'elle est ouverte ; le même clic la ferme.
pub(crate) fn header_button(chat: &ChatView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let c = &t.color;
    let (background, ink, border) = if chat.pins_open {
        (c.accent_soft, c.accent_ink, c.accent)
    } else {
        (c.field, c.text, c.border_strong)
    };
    let base = div()
        .id("chat-pins")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .p(t.space.sm)
        .rounded(t.radius.md)
        .border(t.size.border)
        .border_color(border)
        .bg(background)
        .child(svg().path(icons::PIN).size(t.size.icon).text_color(ink))
        .tooltip(Tooltip::text(PinsLabel::Title.text(ctx.lang)));
    clickable(
        base,
        Some(ctx.intents.on_click(Intent::Pins(PinIntent::Toggle))),
        t,
    )
}

/// Marque d'un message épinglé, à côté de sa date (F219).
pub(crate) fn marker(painter: &Painter<'_>) -> Div {
    let t = painter.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.xs)
        .text_size(t.text.xs)
        .text_color(t.color.muted)
        .child(
            svg()
                .path(icons::PIN)
                .size(t.size.icon_sm)
                .text_color(t.color.muted),
        )
        .child(PinsLabel::Pinned.text(painter.lang))
}

/// Message du fil suivi de ses lignes « Un message a été épinglé. »
/// (F219), hors de la ligne du message : elles ne sont pas des messages.
pub(crate) fn with_notices(
    row: AnyElement,
    message: &MessageView,
    painter: &Painter<'_>,
) -> AnyElement {
    if message.pin.notices == 0 {
        return row;
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .child(row)
        .children((0..message.pin.notices).map(|_| notice(painter)))
        .into_any_element()
}

/// Ligne discrète, en petit et atténuée.
fn notice(painter: &Painter<'_>) -> Div {
    let t = painter.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.sm)
        .px(t.space.md)
        .py(t.space.xs)
        .font_family(t.font.ui)
        .text_size(t.text.xs)
        .text_color(t.color.muted)
        .child(
            svg()
                .path(icons::PIN)
                .size(t.size.icon_sm)
                .text_color(t.color.muted),
        )
        .child(PinsLabel::Notice.text(painter.lang))
}

/// Liste des épinglés, sous le titre de la colonne de droite (F218).
pub(crate) fn list(pins: &PinsView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let body: Vec<AnyElement> = match &pins.body {
        PinsBody::Loading => vec![
            caption(ChatText::Loading.text(ctx.lang), t)
                .px(t.space.md)
                .into_any_element(),
        ],
        PinsBody::Empty => vec![
            caption(PinsLabel::Empty.text(ctx.lang), t)
                .px(t.space.md)
                .into_any_element(),
        ],
        PinsBody::Unavailable => vec![
            caption(PinsLabel::Unavailable.text(ctx.lang), t)
                .px(t.space.md)
                .into_any_element(),
        ],
        PinsBody::Items(items) => items
            .iter()
            .enumerate()
            .map(|(index, item)| row(index, item, ctx).into_any_element())
            .collect(),
    };
    div()
        .id("pins")
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .children(body)
        .children(more(pins.more, ctx))
}

/// Un épinglé : auteur, date, début du texte ; un clic saute au message
/// (F214).
fn row(index: usize, item: &PinItemView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.hover;
    div()
        .id(SharedString::from(format!("pinned-{index}")))
        .flex()
        .flex_col()
        .gap(t.space.hair)
        .px(t.space.md)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.md)
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(t.text.md)
                        .font_weight(t.weight.medium)
                        .text_color(t.color.text)
                        .child(SharedString::from(item.author.clone())),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(t.text.xs)
                        .text_color(t.color.muted)
                        .child(SharedString::from(item.time.clone())),
                ),
        )
        .child(
            div()
                .truncate()
                .text_size(t.text.sm)
                .child(excerpt(&item.excerpt, t)),
        )
        .on_click(ctx.intents.on_click(item.jump.clone()))
}

/// Extrait sur une ligne : un spoiler y reste masqué (F193) ; un mot
/// trouvé par la recherche est mis en évidence (F222).
pub(crate) fn excerpt(parts: &[ExcerptPart], t: &Theme) -> StyledText {
    let mut text = String::new();
    let mut runs = Vec::with_capacity(parts.len());
    for part in parts {
        text.push_str(&part.text);
        let (color, background) = match part.look {
            ExcerptLook::Text => (t.color.body, None),
            // Texte et fond de la même couleur : rien ne se lit.
            ExcerptLook::Spoiler => (t.color.spoiler, Some(t.color.spoiler)),
            ExcerptLook::Highlight => (t.color.accent_ink, Some(t.color.accent_soft)),
        };
        runs.push(run(part.text.len(), color, background, t));
    }
    StyledText::new(text).with_runs(runs)
}

fn run(len: usize, color: Hsla, background_color: Option<Hsla>, t: &Theme) -> TextRun {
    TextRun {
        len,
        font: font(t.font.ui),
        color,
        background_color,
        underline: None,
        strikethrough: None,
    }
}

/// Bas de la liste : épinglés plus anciens à charger, ou chargement.
fn more(more: HistoryView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    let row = div().flex().justify_center().py(t.space.md);
    match more {
        HistoryView::More => Some(row.child(link(
            "pins-more",
            ChatText::LoadOlder.text(ctx.lang),
            ctx.intents.on_click(Intent::Pins(PinIntent::More)),
            t,
        ))),
        HistoryView::Loading => Some(row.child(caption(ChatText::Loading.text(ctx.lang), t))),
        HistoryView::Complete => None,
    }
}
