//! Call view (F181): the name of the voice channel one is in, its
//! participant count, the button of its chat (F184), then the large avatars,
//! ringed with the accent when they speak, with the pictogram of a muted microphone or
//! headset and a single state under the name. A click on an avatar
//! opens the profile (F24). A watched share takes the place of the avatars
//! ([`super::call_share`], F185). Everything is computed by `client-core`.

use disvoice_client_core::app::{CallView, Intent, ParticipantView, StatusTone};
use disvoice_client_core::i18n::{CommonLabel, VoiceLabel};
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::controls::square_button;
use super::widgets::{AvatarSize, Face, avatar, raised, speaking_ring};
use super::{Ctx, call_share, participants};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Call view, in place of the chat: the large avatars, or the watched
/// share with the small avatars above (F185).
pub(crate) fn render(call: &CallView, ctx: &Ctx) -> Div {
    let body = match &call.share {
        Some(share) => call_share::render(call, share, ctx),
        None => avatars(call, ctx),
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .child(header(call, ctx))
        .child(body.flex_1().min_h_0())
}

/// The participants, large.
fn avatars(call: &CallView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div().flex().child(
        div()
            .id("call-avatars")
            .flex()
            .flex_wrap()
            .flex_1()
            .overflow_y_scroll()
            .content_center()
            .justify_center()
            .gap(t.space.x5l)
            .p(t.space.x4l)
            .children(
                call.participants
                    .iter()
                    .map(|participant| person(participant, ctx)),
            ),
    )
}

/// Channel name, participant count, the button that opens the chat of the
/// channel without leaving the call (F184) and "Plus d'options", without action
/// for now (R3).
fn header(call: &CallView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.x2l)
        .flex_none()
        .px(t.space.md)
        .py(t.space.xl)
        .child(title(call, t))
        .child(header_buttons(call, ctx))
}

/// Channel name, truncated if needed, and participant count.
fn title(call: &CallView, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(t.space.xl)
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_size(t.text.call_title)
                .font_weight(t.weight.semibold)
                .text_color(t.color.text)
                .child(SharedString::from(call.title.clone())),
        )
        .child(
            raised(t)
                .flex_none()
                .px(t.space.lg)
                .py(t.space.hair)
                .rounded_full()
                .text_size(t.text.sm)
                .font_weight(t.weight.medium)
                .child(SharedString::from(call.count.clone())),
        )
}

/// Square buttons of the header: the channel chat, then "Plus
/// d'options".
fn header_buttons(call: &CallView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_none()
        .gap(ctx.theme.space.md)
        .child(square_button(
            "call-open-chat",
            icons::MESSAGE_SQUARE,
            VoiceLabel::OpenChat.text(ctx.lang),
            Some(Intent::SelectChannel(call.channel)),
            ctx,
        ))
        .child(square_button(
            "call-more-options",
            icons::ELLIPSIS,
            CommonLabel::MoreOptionsSoon.text(ctx.lang),
            None,
            ctx,
        ))
}

/// A participant: large avatar, name, state; a click opens their profile.
fn person(participant: &ParticipantView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let status_color = match participant.status.tone() {
        StatusTone::Accent => t.color.accent_text,
        StatusTone::Danger => t.color.danger_text,
        StatusTone::Muted => t.color.muted,
    };
    div()
        .id(SharedString::from(format!(
            "call-avatar-{}",
            participant.user
        )))
        .flex()
        .flex_col()
        .items_center()
        .gap(t.space.xl)
        .cursor_pointer()
        .child(ringed(participant, ctx))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(t.space.hair)
                .child(
                    div()
                        .text_size(t.text.lg)
                        .font_weight(t.weight.semibold)
                        .text_color(t.color.text)
                        .child(SharedString::from(participant.name.clone())),
                )
                .child(
                    div()
                        .text_size(t.text.sm)
                        .text_color(status_color)
                        .child(VoiceLabel::Status(participant.status).text(ctx.lang)),
                ),
        )
        .tooltip(Tooltip::text(VoiceLabel::UserCard.text(ctx.lang)))
        .on_click(ctx.intents.on_open_card(participant.card))
}

/// Large avatar ringed with the accent when speaking (F25), with at the bottom
/// right the pictogram of their muted microphone or headset (F140).
fn ringed(participant: &ParticipantView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let badge = (!participant.icons.is_empty()).then(|| {
        raised(t)
            .absolute()
            .right(t.space.xs)
            .bottom(t.space.xs)
            .flex()
            .items_center()
            .justify_center()
            .gap(t.space.hair)
            .min_w(t.size.avatar_badge)
            .h(t.size.avatar_badge)
            .px(t.space.sm)
            .rounded_full()
            .children(
                participant
                    .icons
                    .iter()
                    .map(|state| participants::icon(state, t)),
            )
    });
    let face = Face::new(&participant.monogram, participant.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_xl, t.text.avatar);
    let picture = avatar(face, size, ctx.pictures, t);
    speaking_ring(participant.speaking, t.size.ring, picture, t)
        .relative()
        .p(t.space.xs)
        .children(badge)
}
