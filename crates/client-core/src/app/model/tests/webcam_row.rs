//! The small row above a watched share (F481), without a network: only those
//! whose webcam is on, and nothing at all without one.

use disvoice_protocol::{ShareAudio, VoiceJoinReason};

use super::alerts::voice_joined;
use super::call::call;
use super::share::{A, go_live};
use super::share_watch::{CAROLE, accept_lists, share, two_shares, watch};
use super::videos::{done, webcam};
use super::webcam::filming;
use super::webcams::{off, on, photo, picture};
use super::{BOB, Harness, ME, SALON};
use crate::app::intent::VideoIntent;
use crate::app::model::ShareEvent;
use crate::i18n::ShareLabel;

/// Carole's share watched, Bob and me in the channel, without a webcam.
fn watching() -> Harness {
    let mut harness = two_shares();
    harness.message(A, voice_joined(ME, SALON, VoiceJoinReason::Joined));
    watch(&mut harness, CAROLE);
    accept_lists(&mut harness);
    let people = call(&harness).expect("call view").participants;
    assert!(people.len() > 1, "{people:?}");
    harness
}

fn row(harness: &Harness) -> Vec<u64> {
    let call = call(harness).expect("call view");
    call.row().map(|one| one.user.get()).collect()
}

/// F481, F185: nobody films, nobody is in the row, whether the share is watched
/// or mine; one webcam brings its owner alone, off it takes them away.
#[test]
fn only_those_who_film_are_in_the_row() {
    let mut harness = watching();
    assert!(harness.view().mosaic().is_some());
    assert!(row(&harness).is_empty());
    harness.message(A, on(BOB));
    accept_lists(&mut harness);
    picture(&harness, BOB);
    assert_eq!(row(&harness), [BOB]);
    harness.message(A, off(BOB));
    assert!(row(&harness).is_empty());

    go_live(&mut harness, ShareAudio::Silent);
    done(&mut harness, VideoIntent::StopWatching(share(CAROLE)));
    let mosaic = harness.view().mosaic().cloned().expect("my share");
    assert!(mosaic.tiles.is_empty() && mosaic.mine.is_some());
    assert!(row(&harness).is_empty());
    filming(&mut harness);
    assert_eq!(row(&harness), [ME]);
}

/// F481: a webcam that is on and not seen yet keeps its owner in the row:
/// hidden ("Show"), impossible to show ("Try again"), or on its way.
#[test]
fn a_webcam_not_seen_yet_keeps_the_row() {
    let mut harness = watching();
    harness.message(A, on(BOB));
    accept_lists(&mut harness);
    done(&mut harness, VideoIntent::StopWatching(webcam(BOB)));
    assert!(photo(&harness, BOB).button.is_some());
    assert_eq!(row(&harness), [BOB]);

    done(&mut harness, VideoIntent::Watch(webcam(BOB)));
    let failed = ShareEvent::ViewFailed(webcam(BOB), ShareLabel::NoDecoder.translated());
    harness.model.share_event(failed, &harness.states);
    accept_lists(&mut harness);
    assert!(photo(&harness, BOB).problem.is_some());
    assert_eq!(row(&harness), [BOB]);

    // Mine is on for the others, without a picture here yet.
    let mut harness = watching();
    harness.message(A, on(ME));
    let seats = call(&harness).expect("call view").webcams.seats;
    assert!(seats.is_empty(), "{seats:?}");
    assert_eq!(row(&harness), [ME]);
}

/// F481, F482: a webcam seen elsewhere, over the share of its owner or in a
/// window of its own, is still on: its owner stays in the row.
#[test]
fn a_webcam_seen_elsewhere_keeps_its_owner_in_the_row() {
    for there in [
        VideoIntent::Watch(share(BOB)),
        VideoIntent::OpenWindow(webcam(BOB)),
        VideoIntent::ToggleLarge(webcam(BOB)),
    ] {
        let mut harness = watching();
        harness.message(A, on(BOB));
        accept_lists(&mut harness);
        done(&mut harness, there);
        assert_eq!(row(&harness), [BOB]);
    }
}

/// F479: without any share, a webcam made large keeps everyone above it.
#[test]
fn a_large_webcam_alone_keeps_everyone() {
    let mut harness = watching();
    harness.message(A, on(BOB));
    accept_lists(&mut harness);
    done(&mut harness, VideoIntent::StopWatching(share(CAROLE)));
    done(&mut harness, VideoIntent::ToggleLarge(webcam(BOB)));
    assert!(harness.view().mosaic().is_some());
    let call = call(&harness).expect("call view");
    assert_eq!(call.row().count(), call.participants.len());
    assert!(call.participants.len() > 1);
}
