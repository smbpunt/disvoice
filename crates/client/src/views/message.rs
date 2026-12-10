//! Un message : auteur, date et heure (F31), texte mis en forme avec ses
//! liens, ses spoilers et ses mentions mises en évidence (F190 à F202,
//! F112), surligné s'il me mentionne (F115) ou s'il est visé par un
//! saut (F214), marque « modifié » et actions permises (F33, F34),
//! marque d'épingle et « Épingler » ou « Désépingler » (F217, F219), ligne
//! du message cité et « Répondre » (F211 à F213).
//! Dessiné par la liste virtualisée du fil, hors du contexte des autres
//! vues : il ne reçoit que ce qu'il dessine.

use disvoice_client_core::app::{Intent, MessageView};
use disvoice_client_core::i18n::{ChatText, CommonLabel, Lang};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Styled as _, div,
};

use super::pins;
use super::reactions;
use super::replies;
use super::rich_text;
use super::widgets::link;
use crate::intents::Intents;
use crate::theme::Theme;

/// Ce que le dessin d'un message lit.
pub(crate) struct Painter<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) lang: Lang,
    pub(crate) intents: &'a Intents,
}

/// Ligne d'un message.
pub(crate) fn render(message: &MessageView, ctx: &Painter<'_>) -> impl IntoElement {
    let t = ctx.theme;
    let group = SharedString::from(format!("message-{}", message.id));
    let hover = t.color.hover;
    // Police, taille et couleur posées ici : la liste du fil met chaque
    // message en page à part, sans hériter de la racine.
    div()
        .group(group.clone())
        .w_full()
        .font_family(t.font.ui)
        .text_size(t.text.md)
        .text_color(t.color.text)
        .flex()
        .flex_col()
        .px(t.space.md)
        .py(t.space.xs)
        .rounded(t.radius.md)
        .hover(move |style| style.bg(hover))
        .when(message.mentions_me, |row| {
            row.bg(t.color.mentioned)
                .border_l(t.size.border_thick)
                .border_color(t.color.accent)
        })
        // Message visé par un saut (F214) : couleur du thème, sans
        // animation ni minuterie.
        .when(message.focused, |row| {
            row.bg(t.color.target)
                .border_l(t.size.border_thick)
                .border_color(t.color.mention_ink)
        })
        .when(message.editing, |row| row.bg(t.color.selected))
        .children(
            message
                .quote
                .as_ref()
                .map(|quote| replies::quote(message.id, quote, ctx)),
        )
        .child(heading(message, ctx, group))
        .child(
            div()
                .text_color(t.color.body)
                .whitespace_normal()
                .child(rich_text::render(message.id, &message.text, t, ctx.intents)),
        )
        .children(reactions::chips(message.id, &message.reactions, ctx))
}

fn heading(message: &MessageView, ctx: &Painter<'_>, group: SharedString) -> Div {
    let t = ctx.theme;
    let author = if message.own {
        t.color.accent_text
    } else {
        t.color.text
    };
    let small = |text: SharedString| {
        div()
            .text_size(t.text.xs)
            .text_color(t.color.muted)
            .child(text)
    };
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(
            div()
                .font_weight(t.weight.semibold)
                .text_color(author)
                .child(SharedString::from(message.author.clone())),
        )
        .child(small(SharedString::from(message.time.clone())))
        .when(message.edited, |row| {
            row.child(small(ChatText::Edited.text(ctx.lang).into()))
        })
        .when(message.pin.pinned, |row| row.child(pins::marker(ctx)))
        .child(actions(message, ctx, group))
}

/// Réagir, Répondre, Modifier, Épingler, Supprimer, visibles au survol du
/// message.
fn actions(message: &MessageView, ctx: &Painter<'_>, group: SharedString) -> impl IntoElement {
    let t = ctx.theme;
    let id = message.id;
    div()
        .flex()
        .gap(t.space.xl)
        .ml(t.space.x2l)
        .invisible()
        .group_hover(group, |style| style.visible())
        .children(reactions::react_link(id, &message.reactions, ctx))
        .when(message.can_reply, |row| {
            row.child(replies::reply_link(id, ctx))
        })
        .when(message.can_edit, |row| {
            row.child(link(
                SharedString::from(format!("edit-{id}")),
                CommonLabel::Edit.text(ctx.lang),
                ctx.intents.on_click(Intent::StartEdit(id)),
                t,
            ))
        })
        .children(message.pin.action.as_ref().map(|action| {
            link(
                SharedString::from(format!("pin-{id}")),
                action.label.clone(),
                ctx.intents.on_click(action.intent.clone()),
                t,
            )
        }))
        .when(message.can_delete, |row| {
            row.child(link(
                SharedString::from(format!("delete-{id}")),
                CommonLabel::Delete.text(ctx.lang),
                ctx.intents.on_click(Intent::DeleteMessage(id)),
                t,
            ))
        })
}
