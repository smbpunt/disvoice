//! Watched share in the call view (F185): the small avatars
//! above, the title and state of the share ("Sans son", F122), its
//! volume (F123), "Plein écran", "Ouvrir dans une fenêtre" and "Ne plus
//! regarder" (F154), reduced to their icon when room is short (F263), then
//! the place of the image. The image is not drawn
//! here: the empty place records its rectangle, and [`super::viewer`] paints
//! the image over it, without redrawing this view on every frame. Everything is
//! computed by `client-core`.

use disvoice_client_core::app::{
    CallShareView, CallView, Intent, ParticipantView, ShareStage, VideoIntent, ViewerView,
};
use disvoice_client_core::i18n::{ViewerLabel, VoiceLabel};
use gpui::{
    App, ClickEvent, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, svg,
};

use super::controls::chip;
use super::fit::{Fit, fit};
use super::slider::slider;
use super::widgets::{AvatarSize, Face, avatar, caption, clickable, speaking_ring};
use super::{Ctx, participants};
use crate::icons;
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
                // The scroll clips the row: room for the second ring of a
                // priority speaker (F439).
                .pt(t.space.hair)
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

/// Title and state of the share, volume, and its commands: labelled, or
/// reduced to their icon when room is short, the title then taking the
/// room they free (F263).
fn controls(viewer: &ViewerView, ctx: &Ctx) -> Fit {
    let (labels, icons) = commands(viewer, ctx);
    fit(
        controls_row("share-controls-labels", viewer, labels, ctx),
        controls_row("share-controls-icons", viewer, icons, ctx),
        ctx.theme.viewer.title_min,
    )
}

/// One version of the row; `id` tells the two apart. The title has no
/// width of its own: the row's least width is that of the rest.
fn controls_row(id: &'static str, viewer: &ViewerView, commands: Div, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    div()
        .id(id)
        .flex()
        .w_full()
        .items_center()
        .gap(t.space.x2l)
        .px(t.space.md)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .flex_basis(t.viewer.title_basis)
                .min_w_0()
                .overflow_hidden()
                .child(
                    div()
                        .text_size(t.text.sm)
                        .font_weight(t.weight.semibold)
                        .truncate()
                        .child(SharedString::from(viewer.title.clone())),
                )
                .children(viewer.status.clone().map(|text| caption(text, t))),
        )
        .children(viewer.sound.as_ref().map(|sound| {
            let volume = slider(&sound.volume, "share-volume", ctx.intents, t);
            div().w(t.size.call_volume).flex_none().child(volume)
        }))
        .child(commands)
}

/// A command of the watched share: its label, its icon, its action (none:
/// inactive).
struct Command {
    id: &'static str,
    label: SharedString,
    icon: &'static str,
    intent: Option<VideoIntent>,
}

/// "Plein écran", "Ouvrir dans une fenêtre" and "Ne plus regarder" (F154):
/// labelled, then reduced to their icon with their label in the tooltip.
fn commands(viewer: &ViewerView, ctx: &Ctx) -> (Div, Div) {
    let fullscreen_icon = if viewer.place.fullscreen() {
        icons::EXIT_FULLSCREEN
    } else {
        icons::FULLSCREEN
    };
    let list = [
        Command {
            id: "viewer-fullscreen",
            label: viewer.fullscreen_button.clone().into(),
            icon: fullscreen_icon,
            intent: Some(VideoIntent::ToggleFullscreen(viewer.video)),
        },
        Command {
            id: "viewer-window",
            label: ViewerLabel::OpenInWindow.text(ctx.lang).into(),
            icon: icons::OPEN_WINDOW,
            // Inactive in full screen (F154).
            intent: viewer
                .window_button
                .then_some(VideoIntent::OpenWindow(viewer.video)),
        },
        Command {
            id: "viewer-stop",
            label: ViewerLabel::StopWatching.text(ctx.lang).into(),
            icon: icons::STOP_WATCHING,
            intent: Some(VideoIntent::StopWatching(viewer.video)),
        },
    ];
    let t = ctx.theme;
    let row = || div().flex().flex_none().items_center().gap(t.space.xs);
    let labels = row().children(list.iter().map(|command| {
        let on_click = command.intent.map(|intent| click(intent, ctx));
        chip(command.id, command.label.clone(), false, on_click, t)
    }));
    let icons = row().children(list.iter().map(|command| icon_chip(command, ctx)));
    (labels, icons)
}

/// A command reduced to its icon, the size of a chip; its label in the
/// tooltip.
fn icon_chip(command: &Command, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let base = div()
        .id(command.id)
        .flex()
        .items_center()
        .justify_center()
        .px(t.space.sm)
        .py(t.space.hair)
        .rounded(t.radius.sm)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .child(
            svg()
                .path(command.icon)
                .size(t.size.icon_sm)
                .text_color(t.color.text),
        )
        .tooltip(Tooltip::text(command.label.clone()));
    let on_click = command.intent.map(|intent| click(intent, ctx));
    clickable(base, on_click, t)
}

fn click(intent: VideoIntent, ctx: &Ctx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    ctx.intents.on_click(Intent::Video(intent))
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
