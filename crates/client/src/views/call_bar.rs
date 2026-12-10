//! Floating call bar, at the bottom of every screen while in
//! voice, settings excluded (F166, F182): link status (F07) and, outside
//! the call view, the channel and the server, which lead back to it, and the share
//! being watched (F185); voices volume; microphone and headset (F21, F139);
//! screen share ("Partager" F117, F129; indicator and "Arrêter"
//! F122, F124, F125); "Quitter".
//! Everything is computed by `client-core`.

use disvoice_client_core::app::{
    AppView, CallBarView, Intent, SendingView, ShareIntent, ShareView, VoiceBarView, VoiceLinkView,
};
use disvoice_client_core::i18n::{ShareLabel, VoiceLabel};
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::controls::{chip, danger_chip, mute_buttons};
use super::slider::slider;
use super::widgets::{ButtonKind, button, caption, error_text, raised};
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
            .w_full()
            .justify_center()
            .child(bar),
    )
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
                ButtonKind::Primary,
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
        VoiceLinkView::Unreachable => t.color.danger_text,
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

/// "Partager", or the indicator of the emitted share while it lasts.
fn share(share: &ShareView, ctx: &Ctx) -> Option<Div> {
    if let Some(sending) = &share.sending {
        return Some(sending_bar(sending, ctx));
    }
    let button = share.button.as_ref()?;
    let on_click = button
        .enabled
        .then(|| ctx.intents.on_click(Intent::Share(ShareIntent::Open)));
    Some(
        div().flex().flex_none().child(
            chip(
                "share-open",
                ShareLabel::ShareScreen.text(ctx.lang),
                false,
                on_click,
                ctx.theme,
            )
            .tooltip(Tooltip::text(button.hint.clone())),
        ),
    )
}

/// Permanent indicator: what is shared, "sans son" (F122), the
/// current problem (F125), and "Arrêter".
fn sending_bar(sending: &SendingView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let color = if sending.live {
        t.color.online_text
    } else {
        t.color.pending_ink
    };
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .min_w_0()
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_size(t.text.sm)
                        .font_weight(t.weight.medium)
                        .text_color(color)
                        .truncate()
                        .child(SharedString::from(sending.label.clone())),
                )
                .children(
                    sending
                        .silent
                        .clone()
                        .map(|text| caption(text, t).truncate()),
                )
                .children(error_text(sending.error.as_ref(), t).map(|text| text.truncate())),
        )
        .child(
            danger_chip(
                "share-stop",
                ShareLabel::Stop.text(ctx.lang),
                ctx.intents.on_click(Intent::Share(ShareIntent::Stop)),
                t,
            )
            .flex_none(),
        )
}
