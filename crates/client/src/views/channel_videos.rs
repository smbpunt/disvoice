//! Videos of a voice channel in the channel list, under its participants: the
//! screen shares in progress (F120, F124, F459 to F461) and, for an admin, the
//! webcams that are on (F477).

use disvoice_client_core::app::{
    ChannelItem, Intent, OwnShare, ShareIntent, ShareItemView, VideoIntent, WebcamItemView,
};
use disvoice_client_core::i18n::{ShareLabel, ViewerLabel, WebcamLabel};
use gpui::prelude::FluentBuilder as _;
use gpui::{Div, IntoElement, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::{chip, danger_chip};
use super::widgets::{caption, watchers};

/// The shares, "Watch all", then the webcams.
pub(crate) fn rows(channel: &ChannelItem, ctx: &Ctx) -> Vec<Div> {
    let shares = channel.shares.iter().map(|share| share_row(share, ctx));
    let webcams = channel.webcams.iter().map(|webcam| webcam_row(webcam, ctx));
    shares
        .chain(watch_all(channel, ctx))
        .chain(webcams)
        .collect()
}

/// Webcam that is on, with what turns it off (F477).
fn webcam_row(webcam: &WebcamItemView, ctx: &Ctx) -> Div {
    let id = SharedString::from(format!("webcam-stop-{}", webcam.user));
    let turn_off = ctx.intents.on_click_here(webcam.turn_off.clone());
    let button = WebcamLabel::TurnOff.text(ctx.lang);
    line(webcam.label.clone(), ctx).child(danger_chip(id, button, turn_off, ctx.theme))
}

/// Row of a video: what it is, then its buttons, which the caller adds.
fn line(label: String, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.xs)
        .pl(t.size.indent)
        .py(t.space.hair)
        .text_size(t.text.caption)
        .text_color(t.color.online_text)
        .child(div().flex_1().truncate().child(SharedString::from(label)))
}

/// "Watch all" (F461), under the shares of a channel that has several.
fn watch_all(channel: &ChannelItem, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    let intent = channel.watch_all.clone()?;
    let button = chip(
        SharedString::from(format!("watch-all-{}", channel.id)),
        ViewerLabel::WatchAll.text(ctx.lang),
        false,
        Some(ctx.intents.on_click_here(intent)),
        t,
    );
    let row = div().flex().justify_end().pl(t.size.indent);
    Some(row.py(t.space.hair).child(button))
}

/// Share in progress in this channel (F120): "Watch", "Stop" for
/// an admin (F124), "no sound" (F122).
fn share_row(share: &ShareItemView, ctx: &Ctx) -> Div {
    let row = share_line(share, ctx);
    div()
        .flex()
        .flex_col()
        .child(row)
        .children(watchers_row(share, ctx))
}

fn share_line(share: &ShareItemView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let id = |what: &str| SharedString::from(format!("share-{what}-{}", share.video.user));
    let action = |intent| ctx.intents.on_click_here(intent);
    let watch = share.watch_button().map(|intent| {
        let label = if share.watching {
            ViewerLabel::StopWatching
        } else {
            ViewerLabel::Watch
        };
        let on_click = Some(action(Intent::Video(intent)));
        let label = label.text(ctx.lang);
        chip(id("watch"), label, share.watching, on_click, t)
    });
    line(share.label.clone(), ctx)
        .when(share.silent, |row| {
            row.child(caption(ViewerLabel::SilentInList.text(ctx.lang), t))
        })
        .children(watch)
        .children(share.own.map(|own| own_chip(own, ctx)))
        .when(share.can_stop, |row| {
            row.child(danger_chip(
                id("stop"),
                ShareLabel::Stop.text(ctx.lang),
                action(Intent::Share(ShareIntent::StopOther(share.video.user))),
                t,
            ))
        })
}

/// Hides my own share in the call, or shows it again: for me alone (F459).
fn own_chip(own: OwnShare, ctx: &Ctx) -> impl IntoElement + use<> {
    let label = match own {
        OwnShare::Shown => ViewerLabel::HideOwn,
        OwnShare::Hidden => ViewerLabel::ShowOwn,
    };
    let toggle = Intent::Video(VideoIntent::ToggleOwnShare);
    let on_click = Some(ctx.intents.on_click_here(toggle));
    chip(
        "share-own",
        label.text(ctx.lang),
        false,
        on_click,
        ctx.theme,
    )
}

/// Who watches it, for the one who shares and the admins (F460).
fn watchers_row(share: &ShareItemView, ctx: &Ctx) -> Option<impl IntoElement + use<>> {
    let t = ctx.theme;
    let text = share.watchers.clone()?;
    let id = SharedString::from(format!("share-watchers-{}", share.video.user));
    Some(watchers(id, text, t).pl(t.size.indent))
}
