//! Floating call bar, at the bottom of every screen while in
//! voice, settings excluded (F166, F182): link status (F07) and, outside
//! the call view, the channel and the server, which lead back to it, and the share
//! being watched (F185); voices volume; microphone and headset (F21, F139);
//! "Partager", which opens the launcher or the menu to stop and to add (F448,
//! F458), beside what is shared (F117, F122, F125); "Quitter".
//! Above it, the reminder of a video paused in the call (F535).
//! Everything is computed by `client-core`.

use disvoice_client_core::app::{
    AppView, CallBarView, Intent, LauncherIntent, SendingView, ShareButtonView, ShareMenuRow,
    ShareView, VideoReminderView, VoiceBarView, VoiceLinkView, WatchActionView,
};
use disvoice_client_core::i18n::VoiceLabel;
use gpui::{
    Div, InteractiveElement as _, IntoElement, MouseDownEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::controls::{chip, mute_buttons};
use super::slider::slider;
use super::widgets::{ButtonKind, button, caption, captioned, floating_menu, one_line, raised};
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Call bar, centered at the bottom of the screen; nothing outside voice. Never wider
/// than the column: the link status is cut and the slider
/// shrinks down to its minimum width; beyond that, the buttons, which
/// keep their size, wrap onto a second row. The minimum size
/// of the window (theme) guarantees that this row fits.
pub(crate) fn render(view: &AppView, ctx: &Ctx) -> Option<Div> {
    let call = view.call.as_ref()?;
    let voice = view.voice.as_ref()?;
    let t = ctx.theme;
    let bar = raised(t)
        .flex()
        .flex_wrap()
        .items_center()
        .gap(t.space.x2l)
        .min_w_0()
        .max_w_full()
        .px(t.space.x2l)
        .py(t.space.md)
        .rounded(t.radius.card)
        .child(status(voice, call, ctx))
        .child(actions(view, ctx));
    Some(
        div()
            .flex()
            .flex_none()
            .flex_col()
            .items_center()
            .gap(t.space.md)
            .w_full()
            .children(call.video.as_ref().map(|video| reminder(video, ctx)))
            .child(bar),
    )
}

/// Above the bar, outside the call view: the video waits there, and how to see
/// it (F535).
fn reminder(view: &VideoReminderView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let button = |id: &'static str, action: &WatchActionView, first| {
        let on_click = action.intent.clone();
        let on_click = on_click.map(|intent| ctx.intents.on_click(intent));
        chip(id, action.label.clone(), first, on_click, t).flex_none()
    };
    raised(t)
        .flex()
        .items_center()
        .gap(t.space.md)
        .min_w_0()
        .max_w_full()
        .px(t.space.lg)
        .py(t.space.sm)
        .rounded(t.radius.card)
        .child(caption(view.text.clone(), t).min_w_0().truncate())
        .child(button("video-back", &view.back, true))
        .child(button("video-apart", &view.apart, false))
}

/// Link status and voices volume: the part that yields. The
/// slider starts from its minimum width and takes the room left by
/// the status, up to its normal width; the status is cut when the slider
/// is at its minimum.
fn status(voice: &VoiceBarView, call: &CallBarView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let volume = div()
        .flex_grow()
        .flex_basis(t.size.call_volume_min)
        .min_w(t.size.call_volume_min)
        .max_w(t.size.call_volume)
        .child(slider(&call.volume, "voice-volume", ctx.intents, t));
    div()
        .flex()
        .items_center()
        .gap(t.space.x2l)
        .flex_1()
        .min_w(t.size.call_link_min + t.space.x2l + t.size.call_volume_min)
        .child(link(voice, call, ctx).min_w(t.size.call_link_min))
        .child(volume)
}

/// Microphone and headset, screen share and "Quitter": the buttons keep
/// their size. Only the label of the emitted share is cut, so that the
/// row never exceeds the bar.
fn actions(view: &AppView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .min_w_0()
        .max_w_full()
        .items_center()
        .gap(t.space.x2l)
        .child(mute_buttons("call", &view.controls, ctx).flex_none())
        .children(share(&view.share, ctx))
        .child(
            button(
                "call-leave",
                VoiceLabel::Leave.text(ctx.lang),
                ButtonKind::Leave,
                Some(ctx.intents.on_click(Intent::LeaveVoice)),
                t,
            )
            .flex_none(),
        )
}

/// Link status and, outside the call view, "channel / server",
/// which leads back to the call view (F166), and the watched share (F185).
fn link(voice: &VoiceBarView, call: &CallBarView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let color = match voice.link {
        VoiceLinkView::Connected => t.color.online_text,
        VoiceLinkView::Connecting | VoiceLinkView::Reconnecting => t.color.pending_ink,
        VoiceLinkView::Unreachable => t.color.alert_text,
    };
    let hover = t.color.accent_text;
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(t.text.sm)
                .font_weight(t.weight.medium)
                .text_color(color)
                .truncate()
                .child(SharedString::from(voice.status.clone())),
        )
        .children(call.place.as_ref().map(|place| {
            caption(place.clone(), t)
                .id("call-place")
                .truncate()
                .cursor_pointer()
                .hover(move |style| style.text_color(hover))
                .tooltip(Tooltip::text(VoiceLabel::BackToCall.text(ctx.lang)))
                .on_click(ctx.intents.on_click(Intent::OpenCall))
        }))
        .children(
            call.watching
                .clone()
                .map(|text| caption(text, t).truncate()),
        )
}

/// What is shared (permanent indicators), then the button that opens the launcher or its menu.
fn share(share: &ShareView, ctx: &Ctx) -> Option<Div> {
    let button = share.button.as_ref()?;
    let t = ctx.theme;
    let webcam = share.webcam.as_ref().map(|text| {
        one_line(text.clone())
            .text_size(t.text.sm)
            .font_weight(t.weight.medium)
            .text_color(t.color.online_text)
    });
    // One under the other, never pushed out by the buttons.
    let shown = share.sending.is_some() || webcam.is_some();
    let webcam_error = share.webcam_error.as_ref().map(|text| error_line(text, t));
    let indicators = div()
        .flex()
        .flex_col()
        .min_w(t.size.call_link_min)
        .children(share.sending.iter().flat_map(|shared| sending(shared, ctx)))
        .children(webcam)
        .children(webcam_error);
    Some(
        div()
            .flex()
            .items_center()
            .gap(t.space.md)
            .min_w_0()
            .children(shown.then_some(indicators))
            .child(share_button(button, ctx)),
    )
}

/// The one button, its menu open above it (F458).
fn share_button(view: &ShareButtonView, ctx: &Ctx) -> Div {
    let on_click = view
        .intent
        .clone()
        .map(|intent| ctx.intents.on_click(intent));
    let label = view.label.clone();
    let button = chip(
        "share-open",
        label,
        view.menu.is_some(),
        on_click,
        ctx.theme,
    );
    div()
        .relative()
        .flex()
        .flex_none()
        .child(button.tooltip(Tooltip::text(view.hint.clone())))
        .children(view.menu.as_ref().map(|rows| share_menu(rows, ctx)))
}

fn share_menu(rows: &[ShareMenuRow], ctx: &Ctx) -> impl IntoElement + use<> {
    let t = ctx.theme;
    let hover = t.color.hover;
    let rows = rows.iter().enumerate().map(|(place, row)| {
        div()
            .id(("share-menu", place))
            .px(t.space.lg)
            .py(t.space.sm)
            .rounded(t.radius.md)
            .cursor_pointer()
            .whitespace_nowrap()
            .text_size(t.text.md)
            .text_color(t.color.text)
            .hover(move |style| style.bg(hover))
            .child(SharedString::from(row.label.clone()))
            .on_click(ctx.intents.on_click_here(row.intent.clone()))
    });
    let (outside, zones) = (ctx.intents.clone(), ctx.title_zones.clone());
    let body = raised(t)
        .on_mouse_down_out(move |event: &MouseDownEvent, window, cx| {
            // Stopped before what is under it, the button included, which would
            // open it again; not before the title bar (F556).
            zones.press_outside(event, window, cx);
            outside.send(Intent::Launcher(LauncherIntent::CloseMenu));
        })
        .absolute()
        .bottom_full()
        .right_0()
        .mb(t.space.xs)
        .flex()
        .flex_col()
        .p(t.space.xs)
        .rounded(t.radius.xl)
        .children(rows);
    floating_menu(body)
}

fn error_line(text: &str, t: &Theme) -> Div {
    captioned(one_line(text.to_owned()), t).text_color(t.color.alert_text)
}

/// Permanent indicator: what is shared, "sans son" (F122), the
/// current problem (F125). One line each, all in the column of the indicators: in a box
/// of their own they would be measured at its smallest width, and cut there.
fn sending(sending: &SendingView, ctx: &Ctx) -> impl Iterator<Item = Div> + use<> {
    let t = ctx.theme;
    let color = if sending.live {
        t.color.online_text
    } else {
        t.color.pending_ink
    };
    let label = one_line(sending.label.clone())
        .text_size(t.text.sm)
        .font_weight(t.weight.medium)
        .text_color(color);
    let silent = sending.silent.clone();
    let silent = silent.map(|text| captioned(one_line(text), t));
    let error = sending.error.as_ref().map(|text| error_line(text, t));
    [Some(label), silent, error].into_iter().flatten()
}
