//! Chat du canal affiché : en-tête, historique (F32), messages (F31) et
//! zone d'écriture (F30). Le chat d'un canal vocal se lit sans le
//! rejoindre (F06, F11). Le fil est une liste virtualisée de GPUI (piste
//! retenue par T56) : seuls les messages visibles sont dessinés.

use std::sync::Arc;

use disvoice_client_core::app::{ChannelKindView, ChatView, HistoryView, Intent, ServerView};
use disvoice_client_core::i18n::{ChatText, VoiceLabel};
use gpui::{
    AnyElement, App, Div, IntoElement, ParentElement as _, SharedString, Styled as _, div, list,
};

use super::controls::{accent_button, chip};
use super::message::Painter;
use super::widgets::link;
use super::{Ctx, composer, message, pins, search_results};
use crate::icons;
use crate::theme::{self, Theme};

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
        .child(header(chat, ctx, cx))
        .child(messages(chat, ctx))
        .child(composer::render(chat, ctx, cx))
}

fn header(chat: &ChatView, ctx: &Ctx, cx: &App) -> impl IntoElement {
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
        .child(search_results::bar(chat, ctx, cx))
        .child(pins::header_button(chat, ctx))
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

/// Fil des messages : la ligne de l'historique, un élément par message,
/// puis la ligne des messages suivants (F214). Le nombre d'éléments de la
/// liste est tenu par `chat_list.rs`, qui suit les messages publiés par le
/// modèle. Hors des derniers messages, « Revenir aux derniers messages »
/// flotte en bas du fil.
fn messages(chat: &ChatView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let shown = Arc::clone(&chat.messages);
    let (history, newer) = (chat.history, chat.newer);
    let (title, lang) = (chat.title.clone(), ctx.lang);
    let intents = ctx.intents.clone();
    let menu = ctx.chat_list.menu_anchor().clone();
    let thread = list(ctx.chat_list.state().clone(), move |index, _, cx| {
        let theme = theme::current(cx);
        let painter = Painter {
            theme: &theme,
            lang,
            intents: &intents,
            menu: &menu,
        };
        match index.checked_sub(1) {
            None => history_row(history, &title, &painter),
            Some(index) if index == shown.len() => newer_row(newer, &painter),
            Some(index) => shown.get(index).map_or_else(
                || gpui::Empty.into_any_element(),
                |shown| {
                    let row = message::render(shown, &painter).into_any_element();
                    pins::with_notices(row, shown, &painter)
                },
            ),
        }
    })
    .size_full();
    // Marges posées autour de la liste : elle n'applique pas les siennes.
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .px(t.space.x2l)
        .py(t.space.md)
        .child(thread)
        .children(chat.back_to_latest.then(|| back_to_latest(ctx)))
}

/// « Revenir aux derniers messages » (F214), centré au bas du fil.
fn back_to_latest(ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let button = chip(
        "back-to-latest",
        ChatText::BackToLatest.text(ctx.lang),
        true,
        Some(ctx.intents.on_click(Intent::BackToLatest)),
        t,
    )
    .shadow(vec![t.shadow.floating.clone()]);
    div()
        .absolute()
        .bottom(t.space.xl)
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(button)
}

/// Ligne de l'historique, centrée, en petit.
fn row(t: &Theme) -> Div {
    div()
        .w_full()
        .flex()
        .justify_center()
        .py(t.space.md)
        .font_family(t.font.ui)
        .text_size(t.text.sm)
}

/// Bas de l'historique (F214) : charger les messages suivants,
/// chargement, ou rien aux derniers messages.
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

/// Haut de l'historique : charger plus ancien, chargement, ou début.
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
