//! GIFs of the thread (F241): one animated at a time, under the pointer,
//! and only one small enough to play there; it stops once the thread no
//! longer draws it.

use std::sync::Arc;

use disvoice_protocol::{ImageFormat, ServerMessage};

use super::pictures::{
    arrived, cancels, fetches, file_id, image, picture, pictures, thread, viewer, with_files,
};
use super::pins::SERVER;
use crate::app::intent::PictureIntent;
use crate::app::model::transfers::pictures::FetchPart;
use crate::app::view::{PictureMotion, WholeView};

/// F241: only the GIF under the pointer is fetched whole and animated;
/// leaving it cancels its fetch or stops it.
#[test]
fn one_gif_is_animated_under_the_pointer() {
    let mut harness = thread();
    let still = harness.intent(picture(PictureIntent::Hover(file_id(1))));
    assert!(fetches(&still).is_empty());
    // Left before it arrived: its fetch is cancelled.
    harness.intent(picture(PictureIntent::Hover(file_id(2))));
    let left = harness.intent(picture(PictureIntent::Unhover(file_id(2))));
    assert_eq!(cancels(&left), [(2, FetchPart::Whole)]);
    let hovered = harness.intent(picture(PictureIntent::Hover(file_id(2))));
    assert_eq!(fetches(&hovered), [(2, FetchPart::Whole)]);
    arrived(&mut harness, 2, FetchPart::Whole, b"GIF89a");
    assert_eq!(
        pictures(&harness)[1].animation,
        Some(Arc::from(&b"GIF89a"[..]))
    );
    // A late leave of another picture changes nothing.
    harness.intent(picture(PictureIntent::Unhover(file_id(1))));
    assert!(pictures(&harness)[1].animation.is_some());
    let left = harness.intent(picture(PictureIntent::Unhover(file_id(2))));
    assert!(cancels(&left).is_empty(), "already received");
    assert_eq!(pictures(&harness)[1].animation, None);
}

/// A GIF too large to play in the thread (its decoder would hold more
/// than a thumbnail may) stays still there: nothing is fetched under the
/// pointer. The viewer plays it.
#[test]
fn a_large_gif_stays_still_in_the_thread() {
    let mut harness = thread();
    let large = with_files(202, None, vec![image(5, (800, 600), ImageFormat::Gif)]);
    harness.message(SERVER, ServerMessage::MessageCreated { message: large });
    let shown = super::pictures::shown(&harness, 202).attachments.pictures;
    assert_eq!(shown[0].motion, PictureMotion::Still);
    assert_eq!(pictures(&harness)[1].motion, PictureMotion::Animated);
    assert!(fetches(&harness.intent(picture(PictureIntent::Hover(file_id(5))))).is_empty());
    let opened = harness.intent(shown[0].open.clone());
    assert_eq!(fetches(&opened), [(5, FetchPart::Whole)]);
}

/// The animated GIF scrolled out of the thread, the pointer still over the
/// list: it stops, with no `Unhover`.
#[test]
fn a_gif_scrolled_away_stops() {
    let mut harness = thread();
    harness.intent(picture(PictureIntent::Near(vec![
        file_id(1).into(),
        file_id(2).into(),
    ])));
    let away = harness.intent(picture(PictureIntent::Near(Vec::new())));
    assert_eq!(cancels(&away), [(2, FetchPart::Whole)], "not there yet");
    harness.intent(picture(PictureIntent::Near(vec![file_id(2).into()])));
    harness.intent(picture(PictureIntent::Hover(file_id(2))));
    arrived(&mut harness, 2, FetchPart::Whole, b"GIF89a");
    harness.intent(picture(PictureIntent::Near(vec![file_id(2).into()])));
    assert!(pictures(&harness)[1].animation.is_some(), "still drawn");
    let away = harness.intent(picture(PictureIntent::Near(vec![file_id(1).into()])));
    assert!(cancels(&away).is_empty(), "already received");
    assert_eq!(pictures(&harness)[1].animation, None);
}

/// A click on a GIF before its hover delay ran: the viewer fetches it; the
/// hover told afterwards fetches nothing, and leaving the GIF does not
/// cancel the viewer's transfer (same file, same transfer).
#[test]
fn a_late_hover_does_not_touch_the_viewer_s_fetch() {
    let mut harness = thread();
    let opened = harness.intent(pictures(&harness)[1].open.clone());
    assert_eq!(fetches(&opened), [(2, FetchPart::Whole)]);
    let late = harness.intent(picture(PictureIntent::Hover(file_id(2))));
    assert!(fetches(&late).is_empty() && cancels(&late).is_empty());
    let left = harness.intent(picture(PictureIntent::Unhover(file_id(2))));
    assert!(cancels(&left).is_empty(), "{left:?}");
    arrived(&mut harness, 2, FetchPart::Whole, b"GIF89a");
    let shown = viewer(&harness).map(|shown| shown.picture);
    assert_eq!(shown, Some(WholeView::Ready(Arc::from(&b"GIF89a"[..]))));
}

/// The GIF under the pointer, then clicked: its hover stops, the viewer
/// fetches it anew; closing the viewer cancels that fetch only, and a
/// leave afterwards cancels nothing more.
#[test]
fn the_viewer_opened_on_a_hovered_gif_owns_its_fetch() {
    let mut harness = thread();
    harness.intent(picture(PictureIntent::Hover(file_id(2))));
    let opened = harness.intent(pictures(&harness)[1].open.clone());
    assert_eq!(cancels(&opened), [(2, FetchPart::Whole)]);
    assert_eq!(fetches(&opened), [(2, FetchPart::Whole)]);
    assert!(harness.model.files.pictures.hovered.is_none());
    let left = harness.intent(picture(PictureIntent::Unhover(file_id(2))));
    assert!(cancels(&left).is_empty(), "{left:?}");
    let closed = harness.intent(picture(PictureIntent::Close));
    assert_eq!(cancels(&closed), [(2, FetchPart::Whole)]);
    let left = harness.intent(picture(PictureIntent::Unhover(file_id(2))));
    assert!(cancels(&left).is_empty(), "{left:?}");
}
