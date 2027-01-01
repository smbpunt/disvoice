//! Participant of a voice channel in the channels column (F12, F25,
//! F140, F180): avatar ringed with the accent when speaking, pictograms of the
//! microphone and headset, click to their profile (F24).

use disvoice_client_core::app::{IconTone, ParticipantIcon, ParticipantView};
use disvoice_client_core::i18n::VoiceLabel;
use gpui::{
    Div, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::Ctx;
use super::widgets::{AvatarSize, Face, avatar, speaking_ring};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Participant of a voice channel, under its name (F12): their avatar (F160),
/// surrounded by an accent ring when speaking (F25), doubled with priority
/// (F439), to the right of the name the megaphone of the priority and the icons
/// of their microphone and headset (F109, F140); a click opens their
/// profile (volume F24, moderation for an admin F108–F111).
pub(crate) fn row(participant: &ParticipantView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let text = t.color.text;
    div()
        .id(SharedString::from(format!(
            "participant-{}",
            participant.user
        )))
        .flex()
        .items_center()
        .gap(t.space.md)
        .pl(t.size.indent)
        .py(t.space.hair)
        .text_size(t.text.md)
        .cursor_pointer()
        .text_color(if participant.speaking.is_speaking() {
            t.color.text
        } else {
            t.color.body
        })
        .hover(move |style| style.text_color(text))
        .child(ringed_avatar(participant, ctx))
        .child(
            div()
                .flex_1()
                .truncate()
                .child(SharedString::from(participant.label.clone())),
        )
        .children(participant.icons.iter().map(|state| icon(state, t)))
        .tooltip(Tooltip::text(VoiceLabel::UserCard.text(ctx.lang)))
        .on_click(ctx.intents.on_open_card(participant.card))
}

/// Avatar of a participant, surrounded by an accent ring when speaking
/// (F25).
fn ringed_avatar(participant: &ParticipantView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let face = Face::new(&participant.monogram, participant.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_sm, t.text.micro);
    let picture = avatar(face, size, ctx.pictures, t);
    speaking_ring(participant.speaking, t.size.border_thick, picture, t)
}

/// State icon of a participant (F140): coral if they muted
/// themselves (R5), red if muted by an admin, muted if they only listen (F605),
/// accent for the megaphone of a priority speaker (F439).
pub(crate) fn icon(icon: &ParticipantIcon, t: &Theme) -> impl IntoElement {
    svg()
        .path(icons::path(icon.icon))
        .size(t.size.icon_sm)
        .flex_none()
        .text_color(tint(icon.tone, t))
}

/// Color of a state icon, and of the text that says the same.
pub(super) fn tint(tone: IconTone, t: &Theme) -> Hsla {
    match tone {
        IconTone::SelfMuted => t.color.self_muted,
        IconTone::Alert => t.color.alert_text,
        IconTone::Muted => t.color.muted,
        IconTone::Accent => t.color.accent_text,
    }
}
