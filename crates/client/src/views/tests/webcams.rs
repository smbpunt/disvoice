//! What the views draw of the webcams, checked on their text (the client has
//! no rendering in tests).

use super::section;

const CALL: &str = include_str!("../call.rs");
const ROW: &str = include_str!("../call_row.rs");
const WEBCAM: &str = include_str!("../webcam.rs");

/// F478, F481: large as small, only the picture changes with the webcam: the
/// name, the state and what the microphone is stay the ones of the
/// participant, and a click opens their profile.
#[test]
fn a_rectangle_keeps_the_name_the_state_and_the_ring() {
    let person = section(CALL, "fn person(", "\n}");
    assert!(person.contains("Some(SeatFace::Picture(tile)) => (filmed(participant, tile, ctx)"));
    assert!(person.contains(".child(texts(participant, filmed, ctx)"));
    assert!(person.contains("on_open_card(participant.card)"));
    let texts = section(CALL, "fn texts(", "\n}");
    assert!(texts.contains("participant.name.clone()"));
    assert!(texts.contains("VoiceLabel::Status(participant.status)"));
    // The layer paints over the rectangle: a pictogram there would not be seen.
    assert!(texts.contains("participant.icons.iter().filter(|_| filmed)"));
    let small = section(ROW, "fn small(", "\n}");
    assert!(small.contains("Some(SeatFace::Picture(tile)) => (filmed(participant, tile, ctx)"));
    for kept in ["participant.name", ".icons", "on_open_card"] {
        assert!(small.contains(kept), "{kept}");
    }
    let rectangle = section(WEBCAM, "fn rectangle(", "\n}");
    assert!(rectangle.contains("speaking_frame(participant.speaking, ring, place, t)"));
    let ring = include_str!("../widgets/ring.rs");
    assert!(section(ring, "fn speaking_frame(", "\n}").contains("Shape::Straight"));
    assert!(section(ring, "fn of(", "\n    }").contains("Self::Straight => ring,"));
}

/// F478: only the layer paints a webcam; the photo stays under it until its
/// first frame, with the wait written, never an empty or black rectangle.
#[test]
fn the_photo_stays_until_the_first_frame() {
    assert!(!WEBCAM.contains("VideoSurface"));
    let rectangle = section(WEBCAM, "fn rectangle(", "\n}");
    assert!(rectangle.contains(".child(avatar("));
    assert!(rectangle.contains("TileStage::Video => place.child(ctx.video_places.marker("));
    assert!(section(CALL, "fn filmed(", "\n}").contains("webcam::wait(tile, ctx)"));
    let wait = section(WEBCAM, "fn wait(", "\n}");
    assert!(wait.contains("ViewerLabel::WaitingForImage"));
    let video = include_str!("../video.rs");
    let render = section(video, "impl Render for VideoSurface", "\n}");
    assert!(render.contains("self.seated && self.picture.is_none()"));
    assert!(render.contains("None if self.seated =>"));
    let follow = section(video, "fn follow(", "\n    }");
    assert!(follow.contains("viewer.seated()"));
}

/// F478: a webcam not seen says why, large as small, with the button the model
/// gives; the ones of all the others are hidden from the header.
#[test]
fn a_webcam_not_seen_says_why_and_what_to_do() {
    assert!(section(CALL, "fn person(", "\n}").contains("webcam::note("));
    assert!(section(ROW, "fn small(", "\n}").contains("webcam::small_note("));
    let note = section(WEBCAM, "pub(crate) fn note(", "\n}");
    assert!(note.contains("note.problem.clone()") && note.contains("note.button.clone()"));
    let small = section(WEBCAM, "fn small_note(", "\n}");
    assert!(small.contains("note.problem") && small.contains("note.button"));
    for drawn in [note, small] {
        assert!(drawn.contains("on_click_here(Intent::Video(intent))"));
        assert!(drawn.contains("note.hint") && drawn.contains("Tooltip::text("));
    }
    assert!(!WEBCAM.contains("VideoIntent::"));
    let header = section(CALL, "fn header_buttons(", "\n}");
    assert!(header.contains("webcam::header_button(call, ctx)"));
}

/// F465, F467, F480: the windows are read as long as the model says that they
/// matter, with only my own picture on screen too.
#[test]
fn the_windows_are_read_for_my_own_picture_too() {
    let layer = include_str!("../viewer.rs");
    assert!(layer.contains("view.follows_windows()"));
    assert!(layer.contains("this.follow_system(follows_windows, window, cx)"));
    let follow = section(layer, "fn follow_system(", "\n    }");
    assert!(follow.contains("if !follows {") && !follow.contains("viewers"));
}

/// F478: too many people for the room, one can scroll to all of them: what
/// scrolls does not centre, with webcams as without.
#[test]
fn everyone_can_be_scrolled_to() {
    let centred = section(CALL, "fn centred(", "\n}");
    let (inner, outer) = centred.split_once(".min_h_full();").expect("inner");
    assert!(inner.contains(".content_center()") && !inner.contains("scroll"));
    assert!(outer.contains(".overflow_y_scroll()") && !outer.contains("center"));
    for (view, id) in [(CALL, "call-avatars"), (WEBCAM, "call-gallery")] {
        assert!(view.contains(&format!("centred(\"{id}\", people,")), "{id}");
    }
    assert_eq!(CALL.matches("content_center").count(), 1);
    assert!(!WEBCAM.contains("content_center") && !WEBCAM.contains("_scroll"));
}
