//! Vue d'appel (F181) : le nom du salon vocal où l'on est, son nombre de
//! participants, le bouton de son chat (F184), puis les avatars en grand,
//! cerclés d'accent quand ils parlent, avec le pictogramme d'un micro ou
//! d'un casque coupé et un seul état sous le nom. Un clic sur un avatar
//! ouvre la fiche (F24). Un partage regardé prend la place des avatars
//! ([`super::call_share`], F185). Tout est calculé par `client-core`.

use disvoice_client_core::app::{CallView, Intent, ParticipantView, StatusTone};
use disvoice_client_core::i18n::{CommonLabel, VoiceLabel};
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::controls::square_button;
use super::widgets::{avatar, raised, speaking_ring};
use super::{Ctx, call_share, participants};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Vue d'appel, à la place du chat : les avatars en grand, ou le partage
/// regardé avec les avatars en petit au-dessus (F185).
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

/// Les participants en grand.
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

/// Nom du salon, nombre de participants, le bouton qui ouvre le chat du
/// salon sans quitter l'appel (F184) et « Plus d'options », sans action
/// pour l'instant (R3).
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

/// Nom du salon, tronqué s'il le faut, et nombre de participants.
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

/// Boutons carrés de l'en-tête : le chat du salon, puis « Plus
/// d'options ».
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

/// Un participant : grand avatar, nom, état ; un clic ouvre sa fiche.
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
        .child(ringed(participant, t))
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
        .on_click(ctx.intents.on_click(Intent::OpenUser(participant.user)))
}

/// Grand avatar cerclé d'accent quand il parle (F25), avec en bas à
/// droite le pictogramme de son micro ou de son casque coupé (F140).
fn ringed(participant: &ParticipantView, t: &Theme) -> Div {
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
    let picture = avatar(&participant.monogram, t.size.avatar_xl, t.text.avatar, t);
    speaking_ring(participant.speaking, t.size.ring, picture, t)
        .relative()
        .p(t.space.xs)
        .children(badge)
}
