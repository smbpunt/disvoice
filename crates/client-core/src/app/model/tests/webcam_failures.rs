//! Webcams of the others that cannot be shown, without a network: why is said
//! in their place (F478), and nothing is asked for in a loop.

use crate::state::Role;
use disvoice_protocol::{ErrorCode, ShareAudio};

use super::share::{A, in_voice, started};
use super::share_watch::{CAROLE, accept_lists, share};
use super::videos::{act, done, sent, wanted, webcam};
use super::webcam::filming;
use super::webcams::{bob_films, light, off, on, photo, picture};
use super::{BOB, Harness, ME};
use crate::app::command::{Command, Purpose, ShareRequest};
use crate::app::intent::VideoIntent;
use crate::app::model::ShareEvent;
use crate::app::model::share::MAX_RETRIES;
use crate::i18n::{Lang, ShareLabel};
use crate::servers::RequestError;

/// Fourth participant.
const DAVE: u64 = 4;

fn views_refused(harness: &mut Harness, error: ErrorCode) -> Vec<Command> {
    let (number, _) = harness.model.share.views.in_flight().expect("list sent");
    let purpose = Purpose::Share(ShareRequest::Views(number));
    let result = Err(RequestError::Rejected(error));
    let model = &mut harness.model;
    model.request_answered(A, purpose, result, &harness.states)
}

fn undecodable(harness: &mut Harness, id: u64) -> Vec<Command> {
    let event = ShareEvent::ViewFailed(webcam(id), ShareLabel::NoDecoder.translated());
    harness.model.share_event(event, &harness.states)
}

/// One that cannot be decoded gives the photo back and says why; it is only
/// asked for again by a click, or once turned on again.
#[test]
fn an_undecodable_webcam_says_so_in_its_place() {
    let mut harness = bob_films();
    undecodable(&mut harness, BOB);
    accept_lists(&mut harness);
    assert!(wanted(&harness).is_empty() && harness.view().notice.is_none());
    let note = photo(&harness, BOB);
    assert_eq!(
        note.problem.as_deref(),
        Some("Webcam impossible à afficher")
    );
    let reason = ShareLabel::NoDecoder.text(Lang::Fr);
    assert_eq!(
        note.hint,
        format!("Webcam impossible à afficher : {reason}")
    );
    harness.message(A, on(CAROLE));
    accept_lists(&mut harness);
    assert_eq!(wanted(&harness), light(&[CAROLE]), "not by itself");
    let (label, again) = note.button.expect("again");
    assert_eq!(label, "Réessayer");
    done(&mut harness, again);
    assert_eq!(wanted(&harness), light(&[CAROLE, BOB]));

    undecodable(&mut harness, BOB);
    harness.message(A, off(BOB));
    harness.message(A, on(BOB));
    picture(&harness, BOB);
}

/// Refused by the server, the same; next to a share just asked for, the share
/// is the one that is given up, and said.
#[test]
fn a_refused_webcam_says_so_in_its_place() {
    let mut harness = in_voice(Role::Member);
    harness.message(A, on(BOB));
    let commands = views_refused(&mut harness, ErrorCode::InvalidState);
    assert_eq!(sent(&commands), Some(Vec::new()), "not asked again");
    accept_lists(&mut harness);
    let note = photo(&harness, BOB);
    let hint = "Webcam impossible à afficher : le serveur a refusé de l'envoyer";
    assert_eq!(note.hint, hint);
    assert!(note.button.is_some() && harness.view().notice.is_none());

    let mut harness = in_voice(Role::Member);
    harness.message(A, started(CAROLE, ShareAudio::Silent));
    act(&mut harness, VideoIntent::Watch(share(CAROLE)));
    harness.message(A, on(BOB));
    views_refused(&mut harness, ErrorCode::NotFound);
    if harness.model.share.views.in_flight().is_some() {
        views_refused(&mut harness, ErrorCode::NotFound);
    }
    assert!(harness.view().notice.is_some(), "the share is said");
    assert_eq!(wanted(&harness), light(&[BOB]));
    accept_lists(&mut harness);
    picture(&harness, BOB);
}

/// The video link is lost for good: said in their place without a notice nobody
/// asked for, and nothing is asked in a loop. Without a decoder, there is
/// nothing to try.
#[test]
fn webcams_without_a_link_or_a_decoder_say_so() {
    let mut harness = bob_films();
    for _ in 0..MAX_RETRIES {
        harness
            .model
            .share_event(ShareEvent::SessionLost, &harness.states);
        accept_lists(&mut harness);
        picture(&harness, BOB);
    }
    harness
        .model
        .share_event(ShareEvent::SessionLost, &harness.states);
    assert!(wanted(&harness).is_empty() && harness.view().notice.is_none());
    let (_, again) = photo(&harness, BOB).button.expect("again");
    done(&mut harness, again);
    assert_eq!(wanted(&harness), light(&[BOB]));
    picture(&harness, BOB);

    let none = ShareEvent::WatchSupport(false);
    harness.model.share_event(none, &harness.states);
    harness.message(A, off(BOB));
    harness.message(A, on(BOB));
    assert!(wanted(&harness).is_empty());
    let note = photo(&harness, BOB);
    assert!(note.problem.is_some() && note.button.is_none(), "{note:?}");
}

/// The link back, by a click on one of them or for a share: the others come
/// back too, except one that failed for a reason of its own.
#[test]
fn the_link_back_brings_the_other_webcams_back() {
    let mut harness = bob_films();
    for id in [CAROLE, DAVE] {
        harness.message(A, on(id));
    }
    accept_lists(&mut harness);
    undecodable(&mut harness, DAVE);
    for _ in 0..=MAX_RETRIES {
        let lost = ShareEvent::SessionLost;
        harness.model.share_event(lost, &harness.states);
        accept_lists(&mut harness);
    }
    let (_, again) = photo(&harness, CAROLE).button.expect("again");
    done(&mut harness, again);
    assert_eq!(wanted(&harness), light(&[CAROLE]));
    let up = ShareEvent::SessionUp;
    harness.model.share_event(up, &harness.states);
    assert_eq!(wanted(&harness), light(&[CAROLE, BOB]));
    assert!(photo(&harness, DAVE).problem.is_some());
}

/// Without a decoder, one hidden is still shown again by its button: mine,
/// which needs none, and that of another, which then says why it is not seen.
#[test]
fn a_hidden_webcam_comes_back_without_a_decoder() {
    let mut harness = bob_films();
    filming(&mut harness);
    let none = ShareEvent::WatchSupport(false);
    harness.model.share_event(none, &harness.states);
    for id in [ME, BOB] {
        act(&mut harness, VideoIntent::StopWatching(webcam(id)));
        let note = photo(&harness, id);
        assert!(note.problem.is_none());
        act(&mut harness, note.button.expect("shown again").1);
    }
    picture(&harness, ME);
    assert!(photo(&harness, BOB).problem.is_some());
}
