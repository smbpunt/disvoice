//! Participant d'un salon vocal dans la colonne des salons (F12, F25,
//! F140, F180) : avatar cerclé d'accent quand il parle, pictogrammes du
//! micro et du casque, clic vers sa fiche (F24).

use disvoice_client_core::app::{IconTone, Intent, ParticipantIcon, ParticipantView};
use disvoice_client_core::i18n::VoiceLabel;
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::Ctx;
use super::widgets::avatar;
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Participant d'un canal vocal, sous son nom (F12) : son avatar (F160),
/// entouré d'un anneau d'accent quand il parle (F25), à droite du nom les
/// icônes de son micro et de son casque (F109, F140) ; un clic ouvre sa
/// fiche (volume F24, modération pour un admin F108–F111).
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
        .text_color(if participant.speaking {
            t.color.text
        } else {
            t.color.body
        })
        .hover(move |style| style.text_color(text))
        .child(ringed_avatar(participant, t))
        .child(
            div()
                .flex_1()
                .truncate()
                .child(SharedString::from(participant.label.clone())),
        )
        .children(participant.icons.iter().map(|state| icon(state, t)))
        .tooltip(Tooltip::text(VoiceLabel::UserCard.text(ctx.lang)))
        .on_click(ctx.intents.on_click(Intent::OpenUser(participant.user)))
}

/// Avatar d'un participant, entouré d'un anneau d'accent quand il parle
/// (F25).
fn ringed_avatar(participant: &ParticipantView, t: &Theme) -> Div {
    let ring = if participant.speaking {
        t.color.accent
    } else {
        t.color.transparent
    };
    div()
        .flex_none()
        .rounded_full()
        .border(t.size.border_thick)
        .border_color(ring)
        .child(avatar(
            &participant.monogram,
            t.size.avatar_sm,
            t.text.micro,
            t,
        ))
}

/// Icône d'état d'un participant (F140) : atténuée s'il s'est coupé
/// lui-même, rouge s'il est coupé par un admin.
pub(crate) fn icon(icon: &ParticipantIcon, t: &Theme) -> impl IntoElement {
    let color = match icon.tone {
        IconTone::Muted => t.color.muted,
        IconTone::Danger => t.color.danger_text,
    };
    svg()
        .path(icons::path(icon.icon))
        .size(t.size.icon_sm)
        .flex_none()
        .text_color(color)
}
