//! Chat du canal affiché : en-tête, historique (F32), messages (F31) et
//! zone d'écriture (F30). Le chat d'un canal vocal se lit sans le
//! rejoindre (F06, F11).

use disvoice_client_core::app::{ChannelKindView, ChatView, HistoryView, Intent, ServerView};
use disvoice_client_core::i18n::ChatText;
use gpui::{
    App, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::widgets::link;
use super::{Ctx, composer, message};

/// Colonne du chat.
pub(crate) fn render(server: &ServerView, ctx: &Ctx, cx: &App) -> impl IntoElement {
    let t = ctx.theme;
    let Some(chat) = server.chat() else {
        return div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_color(t.color.muted)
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
    let t = ctx.theme;
    let (icon, note) = match chat.kind {
        ChannelKindView::Text => ("#", None),
        ChannelKindView::Voice => ("\u{266a}", Some(ChatText::VoiceChannelChat.text(ctx.lang))),
    };
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .h(t.size.header)
        .flex_shrink_0()
        .px(t.space.x3l)
        .border_b(t.size.border)
        .border_color(t.color.divider)
        .child(div().text_color(t.color.faint).child(icon))
        .child(
            div()
                .text_size(t.text.lg)
                .font_weight(t.weight.semibold)
                .text_color(t.color.text)
                .child(SharedString::from(chat.title.clone())),
        )
        .children(note.map(|note| {
            div()
                .text_size(t.text.sm)
                .text_color(t.color.muted)
                .child(note)
        }))
}

fn messages(chat: &ChatView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .id("messages")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(ctx.messages_scroll)
        .px(t.space.x2l)
        .py(t.space.md)
        .child(history(chat, ctx))
        .children(
            chat.messages
                .iter()
                .map(|shown| message::render(shown, ctx)),
        )
}

/// Haut de l'historique : charger plus ancien, chargement, ou début.
fn history(chat: &ChatView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let row = div()
        .flex()
        .justify_center()
        .py(t.space.md)
        .text_size(t.text.sm);
    match chat.history {
        HistoryView::More => row.child(link(
            "load-older",
            ChatText::LoadOlder.text(ctx.lang),
            ctx.intents.on_click(Intent::LoadOlder),
            t,
        )),
        HistoryView::Loading => row
            .text_color(t.color.muted)
            .child(ChatText::Loading.text(ctx.lang)),
        HistoryView::Complete => row
            .text_color(t.color.muted)
            .child(ChatText::ChannelStart(chat.title.clone()).text(ctx.lang)),
    }
}
