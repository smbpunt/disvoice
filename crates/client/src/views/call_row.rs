//! Small row of the participants above the watched videos in the call view
//! (F185).

use disvoice_client_core::app::ParticipantView;
use disvoice_client_core::i18n::VoiceLabel;
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::widgets::{AvatarSize, Face, avatar, caption, speaking_ring};
use super::{Ctx, participants};
use crate::tooltip::Tooltip;

/// The participants, small, scrolled when they do not all fit.
pub(crate) fn render(participants: &[ParticipantView], ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .id("call-avatars-small")
        .flex()
        .w_full()
        .gap(t.space.x2l)
        // The scroll clips the row: room for the second ring of a
        // priority speaker (F439).
        .pt(t.space.hair)
        .overflow_x_scroll()
        .children(participants.iter().map(|one| small(one, ctx)))
}

/// A small participant: avatar ringed with the accent when speaking (F25),
/// name and microphone and headset pictograms (F140); a click opens their
/// profile (F24).
fn small(participant: &ParticipantView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .id(SharedString::from(format!(
            "call-small-{}",
            participant.user
        )))
        .flex()
        .flex_none()
        .flex_col()
        .items_center()
        .gap(t.space.xs)
        .cursor_pointer()
        .child(ringed(participant, ctx))
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.xs)
                .max_w(t.size.avatar_xl)
                .child(
                    caption(SharedString::from(participant.name.clone()), t)
                        .text_color(t.color.text)
                        .truncate(),
                )
                .children(
                    participant
                        .icons
                        .iter()
                        .map(|state| participants::icon(state, t)),
                ),
        )
        .tooltip(Tooltip::text(VoiceLabel::UserCard.text(ctx.lang)))
        .on_click(ctx.intents.on_open_card(participant.card))
}

/// Small avatar ringed with the accent when speaking (F25).
fn ringed(participant: &ParticipantView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let face = Face::new(&participant.monogram, participant.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_lg, t.text.xl);
    let picture = avatar(face, size, ctx.pictures, t);
    speaking_ring(participant.speaking, t.size.border_thick, picture, t).p(t.space.hair)
}
