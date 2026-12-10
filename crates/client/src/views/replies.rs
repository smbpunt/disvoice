//! Réponses (F211 à F213), telles que le modèle les a préparées : ligne du
//! message cité au-dessus d'une réponse, action « Répondre », bande
//! « Réponse à {pseudo} » au-dessus de la saisie. Rien n'est décidé ici,
//! aucun compteur n'est tenu ici.

use disvoice_client_core::app::{Intent, MessageId, QuoteView, ReplyBandView, ReplyIntent};
use disvoice_client_core::i18n::ReplyLabel;
use gpui::{
    AnyElement, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::message::Painter;
use super::pins::excerpt;
use super::widgets::link;

/// Ligne du message cité, au-dessus de l'en-tête de la réponse : auteur et
/// début du texte, un clic saute au message (F212, F214). « Message
/// supprimé » ne se clique pas (F213).
pub(crate) fn quote(id: MessageId, quote: &QuoteView, ctx: &Painter<'_>) -> AnyElement {
    let t = ctx.theme;
    let row = div()
        .flex()
        .items_center()
        .gap(t.space.sm)
        .min_w_0()
        .pl(t.space.sm)
        .border_l(t.size.border_thick)
        .border_color(t.color.border_strong)
        .text_size(t.text.sm)
        .text_color(t.color.muted);
    match quote {
        QuoteView::Available {
            author,
            excerpt: parts,
            jump,
        } => {
            let hover = t.color.hover;
            row.id(SharedString::from(format!("quote-{id}")))
                .rounded(t.radius.md)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .child(
                    div()
                        .flex_none()
                        .font_weight(t.weight.semibold)
                        .text_color(t.color.secondary)
                        .child(SharedString::from(author.clone())),
                )
                .child(div().flex_1().min_w_0().truncate().child(excerpt(parts, t)))
                .on_click(ctx.intents.on_click(jump.clone()))
                .into_any_element()
        }
        QuoteView::Unavailable => row
            .child(ReplyLabel::Deleted.text(ctx.lang))
            .into_any_element(),
    }
}

/// « Répondre », parmi les actions du message au survol (F211).
pub(crate) fn reply_link(id: MessageId, ctx: &Painter<'_>) -> impl IntoElement {
    link(
        SharedString::from(format!("reply-{id}")),
        ReplyLabel::Reply.text(ctx.lang),
        ctx.intents.on_click(Intent::Reply(ReplyIntent::Start(id))),
        ctx.theme,
    )
}

/// Bande au-dessus de la saisie : « Réponse à {pseudo} » et « Annuler »
/// (F211).
pub(crate) fn band(band: &ReplyBandView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.md)
        .text_size(t.text.xs)
        .font_weight(t.weight.medium)
        .text_color(t.color.accent_text)
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(SharedString::from(band.label.clone())),
        )
        .child(link(
            "reply-cancel",
            band.cancel_label.clone(),
            ctx.intents.on_click(Intent::Reply(ReplyIntent::Cancel)),
            t,
        ))
}
