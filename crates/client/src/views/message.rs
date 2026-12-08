//! Un message : auteur, date et heure (F31), texte brut avec ses mentions
//! mises en évidence (F112), surligné s'il me mentionne (F115), marque
//! « modifié » et actions permises (F33, F34).

use disvoice_client_core::app::{Intent, MessageView, TextSegment};
use disvoice_client_core::i18n::{ChatText, CommonLabel};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, HighlightStyle, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, StyledText, div,
};

use super::Ctx;
use super::widgets::link;
use crate::theme::Theme;

/// Ligne d'un message.
pub(crate) fn render(message: &MessageView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let group = SharedString::from(format!("message-{}", message.id));
    let hover = t.color.hover;
    div()
        .group(group.clone())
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
        .when(message.editing, |row| row.bg(t.color.selected))
        .child(heading(message, ctx, group))
        .child(
            div()
                .text_color(t.color.body)
                .whitespace_normal()
                .child(body(&message.segments, t)),
        )
}

/// Texte du message, chaque mention sur son fond (F112).
fn body(segments: &[TextSegment], t: &Theme) -> StyledText {
    let mut text = String::new();
    let mut highlights = Vec::new();
    for segment in segments {
        let start = text.len();
        text.push_str(&segment.text);
        if segment.mention {
            let style = HighlightStyle {
                color: Some(t.color.mention_ink),
                background_color: Some(t.color.mention_chip),
                font_weight: Some(t.weight.semibold),
                ..HighlightStyle::default()
            };
            highlights.push((start..text.len(), style));
        }
    }
    StyledText::new(text).with_highlights(highlights)
}

fn heading(message: &MessageView, ctx: &Ctx, group: SharedString) -> Div {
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
        .child(actions(message, ctx, group))
}

/// Modifier et supprimer, visibles au survol du message.
fn actions(message: &MessageView, ctx: &Ctx, group: SharedString) -> impl IntoElement {
    let t = ctx.theme;
    let id = message.id;
    div()
        .flex()
        .gap(t.space.xl)
        .ml(t.space.x2l)
        .invisible()
        .group_hover(group, |style| style.visible())
        .when(message.can_edit, |row| {
            row.child(link(
                SharedString::from(format!("edit-{id}")),
                CommonLabel::Edit.text(ctx.lang),
                ctx.intents.on_click(Intent::StartEdit(id)),
                t,
            ))
        })
        .when(message.can_delete, |row| {
            row.child(link(
                SharedString::from(format!("delete-{id}")),
                CommonLabel::Delete.text(ctx.lang),
                ctx.intents.on_click(Intent::DeleteMessage(id)),
                t,
            ))
        })
}
