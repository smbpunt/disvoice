//! Main part. Its center: home (F150), or invitation to add a server
//! when there is none, "Vos serveurs" tab (F164), offline
//! server, or chat or call view of a synced server (F181, F184), under
//! the reminder of the share watched in its separate window (F154). Over it
//! and the columns beside it: information banners, neutral line when my
//! nickname changed while I was offline (F283).

use disvoice_client_core::app::{Intent, NicknameNoteView, OfflineView, VideoIntent};
use disvoice_client_core::i18n::{CommonLabel, HomeLabel, ServersLabel, ViewerLabel, WelcomeLabel};
use gpui::{App, Div, IntoElement, ParentElement as _, SharedString, Styled as _, div};

use super::controls::chip;
use super::widgets::{ButtonKind, LinkGround, button, link, link_on, panel, two_tone};
use super::{Ctx, admin_storage, call, chat, home, servers, top_bar};
use crate::panels::parts::{Center, Notices, Reminder, Shown};
use crate::theme::Theme;

/// Center of the window, under the share reminders: the chat in its panel, or
/// the call view on the backdrop.
pub(crate) fn center(center: &Center, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let framed = || panel(t).flex().overflow_hidden();
    let body = match center.shown {
        Shown::Empty => centered(
            WelcomeLabel::Welcome.text(ctx.lang),
            HomeLabel::NoServerHint.text(ctx.lang),
            t,
        )
        .child(local_actions(ctx)),
        Shown::Home(page) => home::render(page, ctx),
        Shown::Servers(library) => servers::render(library, ctx, cx),
        Shown::Offline(offline) => offline_view(offline, ctx),
        Shown::Call(call) => call::render(call, ctx),
        Shown::Chat(chat) => framed().child(chat::render(chat, ctx, cx)),
        Shown::NoChannel => framed().child(chat::no_channel(ctx)),
    };
    let reminders = center.reminders.iter().enumerate();
    div()
        .flex()
        .flex_col()
        .size_full()
        .gap(t.space.md)
        .children(reminders.map(|(rank, reminder)| share_reminder(rank, reminder, ctx)))
        .child(body.flex_1().min_h_0())
}

/// Lines over the center and the columns.
pub(crate) fn notices(notices: &Notices, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let nicknames = notices.nicknames.iter().enumerate();
    div()
        .flex()
        .flex_col()
        .w_full()
        .gap(t.space.md)
        .children(notices.notice.map(|notice| notice_bar(notice, ctx)))
        .children(nicknames.map(|(rank, note)| note_bar(rank, note, ctx)))
        .children(notices.reconnecting.map(|text| banner(text, t)))
        // Storage almost full, for an admin of the displayed server (F260).
        .children(
            notices
                .storage
                .map(|alert| admin_storage::alert_banner(alert, ctx)),
        )
}

fn notice_bar(notice: &str, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .flex()
        .flex_none()
        .justify_between()
        .items_center()
        .gap(t.space.md)
        .px(t.space.x2l)
        .py(t.space.md)
        .rounded(t.radius.xl)
        .bg(t.color.alert)
        .text_size(t.text.md)
        .text_color(t.color.on_alert)
        .child(SharedString::from(notice.to_owned()))
        .child(link_on(
            "dismiss-notice",
            CommonLabel::Close.text(ctx.lang),
            ctx.intents.on_click(Intent::DismissNotice),
            LinkGround::Alert,
            t,
        ))
}

/// Neutral line, closed by its link: my nickname changed while I was
/// offline (F283).
fn note_bar(rank: usize, note: &NicknameNoteView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    panel(t)
        .flex()
        .flex_none()
        .justify_between()
        .items_center()
        .gap(t.space.md)
        .px(t.space.x2l)
        .py(t.space.md)
        .rounded(t.radius.xl)
        .text_size(t.text.md)
        .child(SharedString::from(note.text.clone()))
        .child(link(
            ("dismiss-nickname-note", rank),
            CommonLabel::Close.text(ctx.lang),
            ctx.intents.on_click(note.dismiss.clone()),
            t,
        ))
}

/// A video watched in its separate window, with "Ramener", as long as the view
/// gives it (F154).
fn share_reminder(rank: usize, reminder: &Reminder, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let bring_back = Intent::Video(VideoIntent::BringBack(reminder.video));
    panel(t)
        .flex()
        .flex_none()
        .justify_between()
        .items_center()
        .gap(t.space.md)
        .px(t.space.x2l)
        .py(t.space.md)
        .rounded(t.radius.xl)
        .text_size(t.text.md)
        .child(SharedString::from(reminder.text.to_owned()))
        .child(chip(
            ("share-reminder-bring-back", rank),
            ViewerLabel::BringBack.text(ctx.lang),
            false,
            Some(ctx.intents.on_click(bring_back)),
            t,
        ))
}

/// Reconnection in progress on the displayed server.
fn banner(text: &str, t: &Theme) -> Div {
    div()
        .flex_none()
        .px(t.space.x2l)
        .py(t.space.sm)
        .rounded(t.radius.xl)
        .bg(t.color.pending_soft)
        .text_size(t.text.md)
        .font_weight(t.weight.medium)
        .text_color(t.color.pending_ink)
        .child(SharedString::from(text.to_owned()))
}

fn offline_view(offline: &OfflineView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let reconnect = offline
        .can_reconnect
        .then(|| ctx.intents.on_click(Intent::Reconnect(offline.server)));
    let page = centered(&offline.title, &offline.status, t).child(
        div()
            .flex()
            .gap(t.space.md)
            .mt(t.space.x2l)
            .children(offline.can_reconnect.then(|| {
                button(
                    "reconnect",
                    ServersLabel::Retry.text(ctx.lang),
                    ButtonKind::Primary,
                    reconnect,
                    t,
                )
            }))
            .child(button(
                "remove-offline",
                ServersLabel::RemoveThisServer.text(ctx.lang),
                ButtonKind::Secondary,
                Some(ctx.intents.on_click(Intent::RemoveServer(offline.server))),
                t,
            ))
            .child(settings_button(ctx)),
    );
    // Offline, the server opens on its state, with "← Accueil"
    // (F165).
    panel(t)
        .flex()
        .flex_col()
        .child(top_bar::back_home(ctx))
        .child(page.flex_1().min_h_0())
}

/// Adding a server (F01) and settings page, reachable without a server
/// (to import one's identity on a new machine, for example).
fn local_actions(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .gap(t.space.md)
        .mt(t.space.x2l)
        .child(button(
            "empty-add-server",
            ServersLabel::AddServer.text(ctx.lang),
            ButtonKind::Primary,
            Some(ctx.intents.on_click(Intent::OpenAddServer)),
            t,
        ))
        .child(settings_button(ctx))
}

fn settings_button(ctx: &Ctx) -> impl IntoElement {
    button(
        "open-settings",
        CommonLabel::Settings.text(ctx.lang),
        ButtonKind::Secondary,
        Some(ctx.intents.on_click(Intent::OpenSettings)),
        ctx.theme,
    )
}

/// Empty screen, in the center: two-tone title (F158).
fn centered(title: &str, text: &str, t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(t.space.md)
        .size_full()
        .child(
            two_tone(title.to_owned(), text.to_owned(), t.text.title, t)
                .items_center()
                .text_center(),
        )
}
