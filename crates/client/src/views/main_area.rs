//! Main part: home (F150), or invitation to add a server
//! when there is none, "Vos serveurs" tab (F164), offline
//! server, or a synced server: channels with "← Accueil" (F165,
//! F180), chat or call view in the center (F181, F184) and right
//! column, online members or pins (F183, F218); information
//! banners, and reminder of the share watched in its separate window
//! (F154); neutral line when my nickname changed while I was offline
//! (F283).

use disvoice_client_core::app::{
    AppView, CenterView, Intent, MainView, NicknameNoteView, OfflineView, ServerView, VideoIntent,
    ViewerView,
};
use disvoice_client_core::i18n::{CommonLabel, HomeLabel, ServersLabel, ViewerLabel, WelcomeLabel};
use gpui::{App, Div, IntoElement, ParentElement as _, SharedString, Styled as _, div};

use super::controls::chip;
use super::widgets::{ButtonKind, LinkGround, button, link, link_on, panel, two_tone};
use super::{Ctx, call, call_bar, channels, chat, home, servers, side_panel, top_bar};
use crate::theme::Theme;

/// Everything under the top bar, or the whole screen of a server.
pub(crate) fn render(view: &AppView, ctx: &Ctx, cx: &App) -> impl IntoElement {
    let t = ctx.theme;
    let body = match &view.main {
        MainView::Empty => with_reminder(
            centered(
                WelcomeLabel::Welcome.text(ctx.lang),
                HomeLabel::NoServerHint.text(ctx.lang),
                t,
            )
            .child(local_actions(ctx)),
            view,
            ctx,
        ),
        MainView::Home(page) => with_reminder(home::render(page, ctx), view, ctx),
        MainView::Servers(library) => with_reminder(servers::render(library, ctx, cx), view, ctx),
        MainView::Offline(offline) => with_reminder(offline_view(offline, ctx), view, ctx),
        MainView::Server(server) => server_view(server, view, ctx, cx),
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .flex_1()
        .h_full()
        .min_w_0()
        .children(view.notice.as_ref().map(|notice| notice_bar(notice, ctx)))
        .children(
            view.nickname_notes
                .iter()
                .enumerate()
                .map(|(rank, note)| note_bar(rank, note, ctx)),
        )
        .children(banner(view, t))
        .children(storage_alert(view, ctx))
        .child(body.flex_1().min_h_0())
}

/// Synced server: channels column, in the center the chat in its
/// panel or the call view on the backdrop, under the share reminder and
/// above the call bar, whose bottom is that of the columns (R1),
/// then the right column (F183).
fn server_view(server: &ServerView, view: &AppView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let center = match &server.center {
        CenterView::Call(shown) => call::render(shown, ctx),
        CenterView::Chat(_) | CenterView::NoChannel => panel(t)
            .flex()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(chat::render(server, ctx, cx)),
    };
    div()
        .flex()
        .gap(t.space.md)
        .flex_1()
        .min_h_0()
        .child(channels::render(server, view, ctx))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(t.space.md)
                .flex_1()
                .min_w_0()
                .h_full()
                .children(share_reminders(view, ctx))
                .child(center.flex_1().min_h_0())
                .children(call_bar::render(view, ctx)),
        )
        .child(side_panel::render(server, ctx))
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
        .bg(t.color.danger)
        .text_size(t.text.md)
        .text_color(t.color.on_danger)
        .child(SharedString::from(notice.to_owned()))
        .child(link_on(
            "dismiss-notice",
            CommonLabel::Close.text(ctx.lang),
            ctx.intents.on_click(Intent::DismissNotice),
            LinkGround::Danger,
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

/// Screen without chat (home, no server, offline server): the
/// share reminder goes above.
fn with_reminder(body: Div, view: &AppView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(ctx.theme.space.md)
        .children(share_reminders(view, ctx))
        .child(body.flex_1().min_h_0())
}

/// Videos watched in their separate window: a reminder of each above the chat,
/// with "Ramener", as long as the view gives it (F154).
fn share_reminders(view: &AppView, ctx: &Ctx) -> Vec<Div> {
    let viewers = view.share.viewers.iter().enumerate();
    viewers
        .filter_map(|(rank, viewer)| share_reminder(rank, viewer, ctx))
        .collect()
}

fn share_reminder(rank: usize, viewer: &ViewerView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    let reminder = viewer.reminder.as_ref()?;
    let bring_back = Intent::Video(VideoIntent::BringBack(viewer.video));
    Some(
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
            .child(SharedString::from(reminder.clone()))
            .child(chip(
                ("share-reminder-bring-back", rank),
                ViewerLabel::BringBack.text(ctx.lang),
                false,
                Some(ctx.intents.on_click(bring_back)),
                t,
            )),
    )
}

/// Reconnection in progress on the displayed server.
fn banner(view: &AppView, t: &Theme) -> Option<Div> {
    let MainView::Server(server) = &view.main else {
        return None;
    };
    let text = server.banner.as_ref()?;
    Some(
        div()
            .flex_none()
            .px(t.space.x2l)
            .py(t.space.sm)
            .rounded(t.radius.xl)
            .bg(t.color.pending_soft)
            .text_size(t.text.md)
            .font_weight(t.weight.medium)
            .text_color(t.color.pending_ink)
            .child(SharedString::from(text.clone())),
    )
}

/// Storage almost full, for an admin of the displayed server (F260).
fn storage_alert(view: &AppView, ctx: &Ctx) -> Option<Div> {
    let MainView::Server(server) = &view.main else {
        return None;
    };
    let alert = server.storage_alert.as_ref()?;
    Some(super::admin_storage::alert_banner(alert, ctx))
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
