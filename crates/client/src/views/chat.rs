//! Chat of the displayed channel: header, history (F32), messages (F31) and
//! composer (F30); files dropped on it are attached (F235). The chat of a voice channel can be read without
//! joining it (F06, F11). The thread is a GPUI virtualized list (approach
//! chosen by T56): only the visible messages are drawn.

use std::sync::Arc;

use disvoice_client_core::app::{
    ChannelKindView, ChatKindView, ChatView, Field, HistoryView, Intent, ServerView,
};
use disvoice_client_core::i18n::{ChatText, VoiceLabel};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, div, list,
};

use super::controls::{accent_button, chip};
use super::message::Painter;
use super::thread_text::selectable;
use super::widgets::{Ground, inline_name, link};
use super::{Ctx, composer, composer_files, groups, message, pins};
use crate::icons;
use crate::theme::{self, Theme};

/// Chat column.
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
        .on_drop(composer_files::on_drop(ctx.intents.clone()))
        .child(header(chat, ctx, cx))
        .child(messages(chat, ctx))
        .when(chat.kind == ChatKindView::Direct, |column| {
            column.child(groups::typing(chat.typing.as_ref(), t))
        })
        .child(composer::render(chat, ctx, cx))
}

fn header(chat: &ChatView, ctx: &Ctx, cx: &App) -> impl IntoElement {
    let t = ctx.theme;
    let (icon, note) = match chat.kind {
        ChatKindView::Channel(ChannelKindView::Text) => ("#", None),
        ChatKindView::Channel(ChannelKindView::Voice) => {
            ("\u{266a}", Some(ChatText::VoiceChannelChat.text(ctx.lang)))
        }
        ChatKindView::Direct => ("@", None),
    };
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .h(t.size.banner)
        .flex_shrink_0()
        .px(t.space.x3l)
        .border_b(t.size.border)
        .border_color(t.color.divider)
        .child(div().flex_none().text_color(t.color.faint).child(icon))
        // Room taken in order: the "Revenir à l'appel" button keeps
        // its size, the name takes its own, the note (no flex basis, `flex_1`)
        // has only what is left and yields first; the name is only truncated
        // when the note is gone. The empty note also pushes the button to the
        // right.
        .child(inline_name(
            title(&chat.title.text, t),
            &chat.title,
            ctx.input(Field::Rename, cx),
            Ground::Page,
            ctx.intents,
            t,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(t.text.sm)
                .text_color(t.color.muted)
                .children(note),
        )
        .children(
            chat.group
                .as_ref()
                .map(|group| groups::header_actions(group, ctx)),
        )
        .children(pins::header_button(chat, ctx))
        .children(back_to_call(chat, ctx))
}

/// The name of the displayed place.
fn title(name: &str, t: &Theme) -> Div {
    div()
        .truncate()
        .text_size(t.text.lg)
        .font_weight(t.weight.semibold)
        .text_color(t.color.text)
        .child(SharedString::from(name.to_owned()))
}

/// "Revenir à l'appel" (R7), icon and text, at the right of the header:
/// only on the chat of the voice channel one is in.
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

/// Thread of messages: the history row, one item per message,
/// then the next-messages row (F214). The number of items of the
/// list is kept by `chat_list.rs`, which follows the messages published by the
/// model. Away from the latest messages, "Revenir aux derniers messages"
/// floats at the bottom of the thread.
fn messages(chat: &ChatView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let shown = Arc::clone(&chat.messages);
    let (history, newer) = (chat.history, chat.newer);
    let (title, lang) = (chat.title.text.clone(), ctx.lang);
    let intents = ctx.intents.clone();
    let (menu, title_zones) = (ctx.chat_list.menu_anchor().clone(), ctx.title_zones.clone());
    let (pictures, near) = (ctx.pictures.clone(), ctx.near.clone());
    let text = ctx.chat_list.text().clone();
    let channel = chat.id;
    let lead: Arc<[String]> = chat.notices.clone().into();
    let thread = list(ctx.chat_list.state().clone(), move |index, _, cx| {
        let theme = theme::current(cx);
        let painter = Painter {
            theme: &theme,
            lang,
            intents: &intents,
            menu: &menu,
            text: &text,
            title_zones: &title_zones,
            pictures: &pictures,
            near: &near,
        };
        match index.checked_sub(1) {
            None if lead.is_empty() => history_row(history, &title, &painter),
            None => div()
                .flex()
                .flex_col()
                .child(history_row(history, &title, &painter))
                .child(groups::lead(&lead, &theme))
                .into_any_element(),
            Some(index) if index == shown.len() => newer_row(newer, &painter),
            Some(index) => shown.get(index).map_or_else(
                || gpui::Empty.into_any_element(),
                |shown| {
                    near.saw_row(channel, shown.id);
                    let row = message::render(shown, &painter).into_any_element();
                    let row = pins::with_notices(row, shown, &painter);
                    groups::with_marks(row, shown, &painter)
                },
            ),
        }
    })
    .size_full();
    // Margins set around the list: it does not apply its own.
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .px(t.space.x2l)
        .py(t.space.md)
        .child(selectable(thread, ctx))
        .children(chat.back_to_latest.then(|| back_to_latest(ctx)))
}

/// "Revenir aux derniers messages" (F214), centered at the bottom of the thread.
fn back_to_latest(ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let button = chip(
        "back-to-latest",
        ChatText::BackToLatest.text(ctx.lang),
        true,
        Some(ctx.intents.on_click(Intent::BackToLatest)),
        t,
    )
    .shadow(t.shadow.floating.clone())
    // The text under it is neither clicked nor selected.
    .occlude();
    div()
        .absolute()
        .bottom(t.space.xl)
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(button)
}

/// History row, centered, small.
fn row(t: &Theme) -> Div {
    div()
        .w_full()
        .flex()
        .justify_center()
        .py(t.space.md)
        .font_family(t.font.ui)
        .text_size(t.text.sm)
}

/// Bottom of the history (F214): load the next messages,
/// loading, or nothing at the latest messages.
fn newer_row(newer: HistoryView, painter: &Painter<'_>) -> AnyElement {
    let t = painter.theme;
    let lang = painter.lang;
    match newer {
        HistoryView::More => row(t)
            .child(link(
                "load-newer",
                ChatText::LoadNewer.text(lang),
                painter.intents.on_click(Intent::LoadNewer),
                t,
            ))
            .into_any_element(),
        HistoryView::Loading => row(t)
            .text_color(t.color.muted)
            .child(ChatText::Loading.text(lang))
            .into_any_element(),
        HistoryView::Complete => gpui::Empty.into_any_element(),
    }
}

/// Top of the history: load older, loading, or start.
fn history_row(history: HistoryView, title: &str, painter: &Painter<'_>) -> AnyElement {
    let t = painter.theme;
    let lang = painter.lang;
    let row = row(t);
    let row: Div = match history {
        HistoryView::More => row.child(link(
            "load-older",
            ChatText::LoadOlder.text(lang),
            painter.intents.on_click(Intent::LoadOlder),
            t,
        )),
        HistoryView::Loading => row
            .text_color(t.color.muted)
            .child(ChatText::Loading.text(lang)),
        HistoryView::Complete => row
            .text_color(t.color.muted)
            .child(ChatText::ChannelStart(title.to_owned()).text(lang)),
    };
    row.into_any_element()
}
