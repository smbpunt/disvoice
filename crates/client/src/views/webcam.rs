//! Webcams in the call view, at the place of their owners' photo (F478,
//! F481): a rectangle with straight corners, large with everyone around, or
//! small in the row above the watched shares. As for any video, only an empty
//! place is left here, which [`super::viewer`] paints; the photo stays under
//! it until the first frame. A webcam that is on and not seen says why.

use disvoice_client_core::app::{
    CallView, GallerySizes, Intent, ParticipantView, SeatFace, SeatNoteView, TileStage, TileView,
    VideoIntent, gallery_cell,
};
use disvoice_client_core::i18n::ViewerLabel;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Bounds, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels,
    ScrollHandle, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, canvas,
    div, px, size, svg,
};

use super::controls::{chip, square_button};
use super::widgets::{AvatarSize, Face, avatar, captioned, one_line, speaking_frame};
use super::{Ctx, call, playback};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Everyone, webcam or photo, in places of the same size, as large as the room
/// allows ([`gallery_cell`]); scrolled when even the smallest do not all fit.
pub(crate) fn gallery(call: &CallView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let people = call.participants.iter();
    let people = people.map(|one| call::person(one, &call.webcams, ctx));
    let playing = call.playing.as_ref();
    let people = people.chain(playing.map(|playing| playback::tile(playing, true, ctx)));
    let people: Vec<Stateful<Div>> = people.collect();
    let noted = call.webcams.seats.iter();
    let noted = noted.map(|seat| &seat.face).any(|face| match face {
        SeatFace::Photo(_) => true,
        SeatFace::Picture(_) => false,
    });
    let text = if noted {
        t.viewer.seat_text + t.viewer.seat_note
    } else {
        t.viewer.seat_text
    };
    let sizes = GallerySizes {
        gap: t.space.x2l.into(),
        text: text.into(),
        least: t.viewer.seat_min.into(),
    };
    let margin = t.space.x2l;
    let scroll = ctx.scrolls.of("call-gallery");
    div().child(
        canvas(
            move |bounds, window, cx| {
                let mut laid = lay_out(people, bounds, (margin, sizes), &scroll);
                laid.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                laid
            },
            |_, mut laid, window, cx| laid.paint(window, cx),
        )
        .size_full(),
    )
}

/// The places in lines, in the room they get.
fn lay_out(
    people: Vec<Stateful<Div>>,
    bounds: Bounds<Pixels>,
    (margin, sizes): (Pixels, GallerySizes),
    scroll: &ScrollHandle,
) -> AnyElement {
    let room = bounds.size;
    let room = size(room.width - margin * 2., room.height - margin * 2.);
    let room = (room.width.into(), room.height.into());
    let (width, height) = gallery_cell(room, people.len(), sizes);
    let people = people.into_iter();
    let people = div()
        .gap(px(sizes.gap))
        .p(margin)
        .children(people.map(|one| one.flex_none().w(px(width)).h(px(height))));
    call::centred("call-gallery", people, scroll).into_any_element()
}

/// The rectangle of a webcam, framed when its owner speaks (F25), the size
/// given by the caller; `photo`: that of their photo under it.
pub(crate) fn rectangle(
    (participant, tile): (&ParticipantView, &TileView),
    (ring, photo): (Pixels, AvatarSize),
    ctx: &Ctx,
) -> Div {
    let t = ctx.theme;
    let face = Face::new(&participant.monogram, participant.photo.as_ref());
    let place = div()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .bg(t.color.card)
        .child(avatar(face, photo, ctx.pictures, t));
    let place = match tile.stage {
        TileStage::Video => place.child(ctx.video_places.marker(tile.viewer.video)),
        TileStage::Fullscreen | TileStage::Covered => place,
    };
    speaking_frame(participant.speaking, ring, place, t)
}

/// What is said over the photo of a large rectangle as long as its picture has
/// not come.
pub(crate) fn wait(tile: &TileView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    let waiting = || ViewerLabel::WaitingForImage.text(ctx.lang).to_owned();
    let text = tile.viewer.status.clone().unwrap_or_else(waiting);
    (tile.stage == TileStage::Video).then(|| {
        div()
            .absolute()
            .bottom(t.space.xs)
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                captioned(one_line(text), t)
                    .px(t.space.sm)
                    .rounded(t.radius.sm)
                    .bg(t.color.raised),
            )
    })
}

/// Under the state of someone whose webcam is on and not seen: why, and the
/// button that shows it.
pub(crate) fn note(user: SharedString, note: &SeatNoteView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let problem = note.problem.clone();
    let button = note.button.clone().map(|(label, intent)| {
        let on_click = ctx.intents.on_click_here(Intent::Video(intent));
        let id = SharedString::from(format!("webcam-again-{user}"));
        chip(id, label, false, Some(on_click), t).flex_none()
    });
    div()
        .id(SharedString::from(format!("webcam-note-{user}")))
        .flex()
        .items_center()
        .justify_center()
        .gap(t.space.md)
        .max_w_full()
        .pt(t.space.xs)
        .children(problem.map(|text| problem_text(text, t)))
        .children(button)
        .tooltip(Tooltip::text(note.hint.clone()))
}

fn problem_text(text: String, t: &Theme) -> Div {
    captioned(one_line(text), t).text_color(t.color.alert_text)
}

/// The same beside a name of the small row: an icon, which says it in its
/// tooltip.
pub(crate) fn small_note(user: SharedString, note: &SeatNoteView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let ink = match note.problem {
        Some(_) => t.color.alert_text,
        None => t.color.muted,
    };
    let hint = match (&note.problem, &note.button) {
        // The tooltip is the only place that names what a click does.
        (Some(_), Some((label, _))) => format!("{} \u{2013} {label}", note.hint),
        (Some(_), None) | (None, _) => note.hint.clone(),
    };
    let intent = note.button.as_ref().map(|(_, intent)| *intent);
    div()
        .id(SharedString::from(format!("webcam-small-note-{user}")))
        .flex_none()
        .child(
            svg()
                .path(icons::VIDEO_OFF)
                .size(t.size.icon_sm)
                .text_color(ink),
        )
        .tooltip(Tooltip::text(hint))
        .when_some(intent, |icon, intent: VideoIntent| {
            let on_click = ctx.intents.on_click_here(Intent::Video(intent));
            icon.cursor_pointer().on_click(on_click)
        })
}

/// Hides or shows the webcams of all the others (F478); absent when none is
/// on.
pub(crate) fn header_button(call: &CallView, ctx: &Ctx) -> Option<Stateful<Div>> {
    let button = call.webcams.button.as_ref()?;
    let icon = if button.shown {
        icons::VIDEO
    } else {
        icons::VIDEO_OFF
    };
    let intent = Some(Intent::Video(button.intent));
    Some(square_button(
        "call-webcams",
        icon,
        &button.label,
        intent,
        ctx,
    ))
}
