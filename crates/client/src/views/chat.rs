//! Chat du canal affiché : en-tête, historique (F32), messages (F31) et
//! zone d'écriture (F30). Le chat d'un canal vocal se lit sans le
//! rejoindre (F06, F11).

use disvoice_client_core::app::{ChannelKindView, ChatView, HistoryView, Intent, ServerView};
use disvoice_client_core::i18n::{ChatText, VoiceLabel};
use gpui::{
    App, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::controls::accent_button;
use super::widgets::link;
use super::{Ctx, composer, message};
use crate::icons;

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
        .child(div().flex_none().text_color(t.color.faint).child(icon))
        // Place prise dans l'ordre : le bouton « Revenir à l'appel » garde
        // sa taille, le nom prend la sienne, la note (sans base, `flex_1`)
        // n'a que le reste et cède la première ; le nom ne se tronque que
        // quand la note a disparu. La note vide pousse aussi le bouton à
        // droite.
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(t.text.lg)
                .font_weight(t.weight.semibold)
                .text_color(t.color.text)
                .child(SharedString::from(chat.title.clone())),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(t.text.sm)
                .text_color(t.color.muted)
                .children(note),
        )
        .children(back_to_call(chat, ctx))
}

/// « Revenir à l'appel » (R7), icône et texte, à droite de l'en-tête :
/// seulement sur le chat du salon vocal où l'on est.
fn back_to_call(chat: &ChatView, ctx: &Ctx) -> Option<impl IntoElement> {
    let intent = chat.call.back_to_call()?;
    Some(accent_button(
        "chat-back-to-call",
        icons::PHONE,
        VoiceLabel::BackToCall.text(ctx.lang),
        intent,
        ctx,
    ))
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
