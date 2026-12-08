//! Un message : auteur, date et heure (F31), texte brut avec ses mentions
//! mises en évidence (F112), surligné s'il me mentionne (F115), marque
//! « modifié » et actions permises (F33, F34).

use disvoice_client_core::app::{Intent, MessageView, TextSegment};
use disvoice_client_core::i18n::{ChatText, CommonLabel};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, StyledText, div, rgb, rgba,
};

use super::Ctx;
use super::widgets::link;
use crate::theme;

/// Ligne d'un message.
pub(crate) fn render(message: &MessageView, ctx: &Ctx) -> impl IntoElement {
    let group = SharedString::from(format!("message-{}", message.id));
    div()
        .group(group.clone())
        .flex()
        .flex_col()
        .px_2()
        .py_1()
        .rounded_md()
        .hover(|style| style.bg(rgb(theme::CHANNELS_BG)))
        .when(message.mentions_me, |row| {
            row.bg(rgba(theme::MENTIONED_BG))
                .border_l_2()
                .border_color(rgb(theme::PENDING))
        })
        .when(message.editing, |row| row.bg(rgb(theme::INPUT_BG)))
        .child(heading(message, ctx, group))
        .child(
            div()
                .text_color(rgb(theme::TEXT))
                .whitespace_normal()
                .child(body(&message.segments)),
        )
}

/// Texte du message, chaque mention sur fond d'accent (F112).
fn body(segments: &[TextSegment]) -> StyledText {
    let mut text = String::new();
    let mut highlights = Vec::new();
    for segment in segments {
        let start = text.len();
        text.push_str(&segment.text);
        if segment.mention {
            let style = HighlightStyle {
                background_color: Some(rgba(theme::MENTION_BG).into()),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..HighlightStyle::default()
            };
            highlights.push((start..text.len(), style));
        }
    }
    StyledText::new(text).with_highlights(highlights)
}

fn heading(message: &MessageView, ctx: &Ctx, group: SharedString) -> Div {
    let author = if message.own {
        theme::ACCENT
    } else {
        theme::TEXT
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_color(rgb(author))
                .child(SharedString::from(message.author.clone())),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(theme::MUTED))
                .child(SharedString::from(message.time.clone())),
        )
        .when(message.edited, |row| {
            row.child(
                div()
                    .text_xs()
                    .text_color(rgb(theme::MUTED))
                    .child(ChatText::Edited.text(ctx.lang)),
            )
        })
        .child(actions(message, ctx, group))
}

/// Modifier et supprimer, visibles au survol du message.
fn actions(message: &MessageView, ctx: &Ctx, group: SharedString) -> impl IntoElement {
    let id = message.id;
    div()
        .flex()
        .gap_3()
        .ml_4()
        .invisible()
        .group_hover(group, |style| style.visible())
        .when(message.can_edit, |row| {
            row.child(link(
                SharedString::from(format!("edit-{id}")),
                CommonLabel::Edit.text(ctx.lang),
                ctx.intents.on_click(Intent::StartEdit(id)),
            ))
        })
        .when(message.can_delete, |row| {
            row.child(link(
                SharedString::from(format!("delete-{id}")),
                CommonLabel::Delete.text(ctx.lang),
                ctx.intents.on_click(Intent::DeleteMessage(id)),
            ))
        })
}
