//! Small row above the watched videos in the call view: those the model keeps
//! there, the webcams alone during a share or a video (F481).

use disvoice_client_core::app::{CallView, ParticipantView, SeatFace, TileView};
use disvoice_client_core::i18n::VoiceLabel;
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::widgets::{AvatarSize, Face, avatar, caption, speaking_ring};
use super::{Ctx, participants, playing, webcam};
use crate::tooltip::Tooltip;

/// Small, scrolled when they do not all fit; `None` when there is nobody: neither its place nor the gap under it are kept.
pub(crate) fn render(call: &CallView, ctx: &Ctx) -> Option<Stateful<Div>> {
    let t = ctx.theme;
    let mut people = call.row().peekable();
    people.peek()?;
    let row = div()
        .id("call-avatars-small")
        .flex()
        .w_full()
        .gap(t.space.x2l)
        // The scroll clips the row: room for the second ring of a
        // priority speaker (F439).
        .pt(t.space.hair)
        .overflow_x_scroll()
        .children(people.map(|one| small(one, call.webcams.seat(one.user), ctx)))
        .children(
            call.row_playing()
                .iter()
                .map(|one| playing::small(one, ctx)),
        );
    Some(row)
}

/// A small participant: webcam or avatar, ringed with the accent when speaking (F25),
/// name and microphone and headset pictograms (F140); a click opens their
/// profile (F24).
fn small(participant: &ParticipantView, seat: Option<&SeatFace>, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let user = SharedString::from(participant.user.to_string());
    let (picture, note) = match seat {
        Some(SeatFace::Picture(tile)) => (filmed(participant, tile, ctx), None),
        Some(SeatFace::Photo(note)) => (ringed(participant, ctx), Some(note)),
        None => (ringed(participant, ctx), None),
    };
    let note = note.map(|note| webcam::small_note(user.clone(), note, ctx));
    div()
        .id(SharedString::from(format!("call-small-{user}")))
        .flex()
        .flex_none()
        .flex_col()
        .items_center()
        .gap(t.space.xs)
        .cursor_pointer()
        .child(picture)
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
                )
                .children(note),
        )
        .tooltip(Tooltip::text(VoiceLabel::UserCard.text(ctx.lang)))
        .on_click(ctx.intents.on_open_card(participant.card))
}

/// Their webcam, as high as a ringed avatar.
fn filmed(participant: &ParticipantView, tile: &TileView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let ring = t.size.border_thick;
    let size = AvatarSize::new(t.size.avatar_lg, t.text.xl);
    webcam::rectangle((participant, tile), (ring, size), ctx)
        .w(t.viewer.seat_small)
        .h(t.size.avatar_lg + (ring + t.space.hair) * 2.)
}

/// Small avatar ringed with the accent when speaking (F25).
fn ringed(participant: &ParticipantView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let face = Face::new(&participant.monogram, participant.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_lg, t.text.xl);
    let picture = avatar(face, size, ctx.pictures, t);
    speaking_ring(participant.speaking, t.size.border_thick, picture, t).p(t.space.hair)
}
