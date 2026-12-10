//! Watched share in the call view (F185): the small avatars
//! above, the title and state of the share ("Sans son", F122), its
//! volume (F123), "Plein écran", "Ouvrir dans une fenêtre" and "Ne plus
//! regarder" (F154), then the place of the image. The image is not drawn
//! here: the empty place records its rectangle, and [`super::viewer`] paints
//! the image over it, without redrawing this view on every frame. Everything is
//! computed by `client-core`.

use disvoice_client_core::app::{
    CallShareView, CallView, Intent, ParticipantView, ShareIntent, ShareStage, ViewerView,
};
use disvoice_client_core::i18n::{ViewerLabel, VoiceLabel};
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::controls::chip;
use super::slider::slider;
use super::widgets::{avatar, caption, speaking_ring};
use super::{Ctx, participants};
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Small avatars, share controls, then the place of the image.
pub(crate) fn render(call: &CallView, share: &CallShareView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .pb(t.space.md)
        .child(
            div()
                .id("call-avatars-small")
                .flex()
                .flex_none()
                .gap(t.space.x2l)
                .px(t.space.md)
                .overflow_x_scroll()
                .children(
                    call.participants
                        .iter()
                        .map(|participant| small(participant, ctx)),
                ),
        )
        .child(controls(&share.viewer, ctx))
        .child(picture(share.stage, ctx).flex_1().min_h_0())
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
        .child(ringed(participant, t))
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
        .on_click(ctx.intents.on_click(Intent::OpenUser(participant.user)))
}

/// Small avatar ringed with the accent when speaking (F25).
fn ringed(participant: &ParticipantView, t: &Theme) -> Div {
    let picture = avatar(&participant.monogram, t.size.avatar_lg, t.text.xl, t);
    speaking_ring(participant.speaking, t.size.border_thick, picture, t).p(t.space.hair)
}

/// Title and state of the share, volume, and its controls.
fn controls(viewer: &ViewerView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.x2l)
        .px(t.space.md)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(t.text.sm)
                        .font_weight(t.weight.semibold)
                        .truncate()
                        .child(SharedString::from(viewer.title.clone())),
                )
                .children(viewer.status.clone().map(|text| caption(text, t))),
        )
        .child(div().w(t.size.call_volume).flex_none().child(slider(
            &viewer.volume,
            "share-volume",
            ctx.intents,
            t,
        )))
        .child(commands(viewer, ctx, t))
}

/// "Plein écran", "Ouvrir dans une fenêtre" and "Ne plus regarder".
fn commands(viewer: &ViewerView, ctx: &Ctx, t: &Theme) -> Div {
    let share = |intent| ctx.intents.on_click(Intent::Share(intent));
    div()
        .flex()
        .flex_none()
        .gap(t.space.xs)
        .child(chip(
            "viewer-fullscreen",
            viewer.fullscreen_button.clone(),
            false,
            Some(share(ShareIntent::ToggleFullscreen)),
            t,
        ))
        .child(chip(
            "viewer-window",
            ViewerLabel::OpenInWindow.text(ctx.lang),
            false,
            // Inactive in full screen (F154).
            viewer.window_button.then(|| share(ShareIntent::OpenWindow)),
            t,
        ))
        .child(chip(
            "viewer-stop",
            ViewerLabel::StopWatching.text(ctx.lang),
            false,
            Some(share(ShareIntent::StopWatching)),
            t,
        ))
}

/// Place of the image: recorded to paint the image in it, full-screen
/// reminder, or empty under a window that covers the main window.
fn picture(stage: ShareStage, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let place = div()
        .flex()
        .items_center()
        .justify_center()
        .mx(t.space.md)
        .bg(t.color.video);
    match stage {
        ShareStage::Video => place.child(ctx.video_slot.marker()),
        ShareStage::Fullscreen => place.child(
            caption(ViewerLabel::ShownFullscreen.text(ctx.lang), t).text_color(t.color.on_video),
        ),
        ShareStage::Covered => place,
    }
}
