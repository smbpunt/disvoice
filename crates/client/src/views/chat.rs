//! Chat du canal affiché : en-tête, historique (F32), messages (F31) et
//! zone d'écriture (F30). Le chat d'un canal vocal se lit sans le
//! rejoindre (F06, F11).

use disvoice_client_core::app::{ChannelKindView, ChatView, HistoryView, Intent, ServerView};
use disvoice_client_core::i18n::ChatText;
use gpui::{
    App, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px, rgb,
};

use super::widgets::link;
use super::{Ctx, composer, message};
use crate::theme;

/// Colonne du chat.
pub(crate) fn render(server: &ServerView, ctx: &Ctx, cx: &App) -> impl IntoElement {
    let Some(chat) = &server.chat else {
        return div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(theme::MUTED))
            .child(ChatText::NoChannel.text(ctx.lang));
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .child(header(chat, ctx))
        .child(messages(chat, ctx))
        .child(composer::render(chat, ctx, cx))
}

fn header(chat: &ChatView, ctx: &Ctx) -> impl IntoElement {
    let (icon, note) = match chat.kind {
        ChannelKindView::Text => ("#", None),
        ChannelKindView::Voice => ("\u{266a}", Some(ChatText::VoiceChannelChat.text(ctx.lang))),
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .h(px(48.))
        .flex_shrink_0()
        .px_4()
        .border_b_1()
        .border_color(rgb(theme::SERVERS_BG))
        .child(div().text_color(rgb(theme::MUTED)).child(icon))
        .child(
            div()
                .text_color(rgb(theme::TEXT))
                .child(SharedString::from(chat.title.clone())),
        )
        .children(note.map(|note| div().text_sm().text_color(rgb(theme::MUTED)).child(note)))
}

fn messages(chat: &ChatView, ctx: &Ctx) -> impl IntoElement {
    div()
        .id("messages")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(ctx.messages_scroll)
        .px_4()
        .py_2()
        .child(history(chat, ctx))
        .children(
            chat.messages
                .iter()
                .map(|shown| message::render(shown, ctx)),
        )
}

/// Haut de l'historique : charger plus ancien, chargement, ou début.
fn history(chat: &ChatView, ctx: &Ctx) -> Div {
    let row = div().flex().justify_center().py_2().text_sm();
    match chat.history {
        HistoryView::More => row.child(link(
            "load-older",
            ChatText::LoadOlder.text(ctx.lang),
            ctx.intents.on_click(Intent::LoadOlder),
        )),
        HistoryView::Loading => row
            .text_color(rgb(theme::MUTED))
            .child(ChatText::Loading.text(ctx.lang)),
        HistoryView::Complete => row
            .text_color(rgb(theme::MUTED))
            .child(ChatText::ChannelStart(chat.title.clone()).text(ctx.lang)),
    }
}
