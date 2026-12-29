//! The music of a channel, as the voice task is ordered to play it and as it
//! says it does (F523, F525, F544).

use disvoice_protocol::RetryDelay;
use disvoice_protocol::companion::CompanionFailure;

use super::notes::{Written, written};
use super::*;
use crate::voice::{Cue, Motion, Sounded};

/// A queue of music started at 0, whose pieces, of 100 s, are 1, 2 and 3.
fn queue() -> Queue {
    let timed = |id, requester| {
        let mut entry = entry(id, requester);
        entry.shown.duration_ms = Some(length(100));
        entry
    };
    let mut queue = music(timed(1, 1));
    queue.add(timed(2, 1)).unwrap();
    queue.add(timed(3, 2)).unwrap();
    queue
}

fn cue(queue: &Queue) -> Cue {
    queue.cue().unwrap()
}

/// The voice task says this of the last order.
fn says(queue: &mut Queue, what: Sounded, now: u64) -> Outcome {
    let id = cue(queue).id();
    queue.sounded(id, what, s(now))
}

fn starts(queue: &mut Queue, position: u64, now: u64) -> Outcome {
    let position = s(position);
    says(queue, Sounded::Started { position }, now)
}

/// The first piece, heard since 1 s.
fn heard() -> Queue {
    let mut queue = queue();
    assert_eq!(starts(&mut queue, 0, 1), Outcome::Current);
    assert_eq!(
        written(&mut queue),
        [Written::Note(1, PlaybackOutcome::Launched)]
    );
    queue
}

use PlaybackState::{Loading, Paused, Playing, Waiting};

/// F544: the clock follows what is heard: it loads, plays from where the sound
/// starts, waits with it, and the piece leaves its note when it is heard.
#[test]
fn the_clock_follows_the_sound() {
    let mut queue = queue();
    let first = cue(&queue);
    assert_eq!((first.motion, first.position), (Motion::Play, s(0)));
    assert_eq!((first.opens_at, first.length), (s(0), Some(s(100))));
    assert_eq!(first.next.as_ref().unwrap().entry.get(), 2);
    assert_eq!(told(&queue, 4), (Loading, 0));
    assert_eq!(written(&mut queue), []);
    assert_eq!(starts(&mut queue, 0, 5), Outcome::Current);
    assert_eq!(
        written(&mut queue),
        [Written::Note(1, PlaybackOutcome::Launched)]
    );
    assert_eq!(told(&queue, 15), (Playing, 10));
    assert_eq!(cue(&queue), first, "the same order");
    assert_eq!(says(&mut queue, Sounded::Dry, 20), Outcome::Current);
    assert_eq!(told(&queue, 40), (Loading, 15));
    assert_eq!(starts(&mut queue, 15, 40), Outcome::Current);
    assert_eq!(told(&queue, 41), (Playing, 16));
    assert_eq!(written(&mut queue), []);
}

/// Its end is that of its sound, not the length that is shown; the next one
/// comes at once.
#[test]
fn a_piece_ends_with_its_sound() {
    for end in [90, 400] {
        let mut queue = heard();
        assert_eq!(queue.deadline(), None);
        assert_eq!(says(&mut queue, Sounded::Over, end), Outcome::Next);
        assert_eq!((current(&queue), cue(&queue).opens_at), (2, s(end)));
        assert_eq!(told(&queue, end), (Loading, 0));
        assert_eq!(written(&mut queue), []);
    }
}

/// F523: a jump, a pause and a resumption are new orders, from there; what is
/// told of the one before is ignored.
#[test]
fn each_control_is_a_new_order() {
    let mut queue = heard();
    let position_ms = at(30);
    let steps = [
        (PlaybackAction::Seek { position_ms }, Motion::Play, Loading),
        (PlaybackAction::Pause { position_ms }, Motion::Hold, Paused),
        (PlaybackAction::Seek { position_ms }, Motion::Hold, Paused),
        (
            PlaybackAction::Resume { position_ms },
            Motion::Play,
            Loading,
        ),
    ];
    for (action, motion, state) in steps {
        let old = cue(&queue).id();
        assert_eq!(queue.control(action, s(10)), Ok(Outcome::Current));
        let new = cue(&queue);
        assert_ne!(new.id(), old);
        assert_eq!((new.motion, new.position), (motion, s(30)));
        assert_eq!(told(&queue, 12), (state, 30));
        let position = s(5);
        for what in [Sounded::Started { position }, Sounded::Dry, Sounded::Over] {
            assert_eq!(queue.sounded(old, what, s(11)), Outcome::Unchanged);
        }
    }
    assert_eq!(starts(&mut queue, 30, 12), Outcome::Current);
    assert_eq!(told(&queue, 13), (Playing, 31));
    // Beyond the length that is shown: the next piece (F523).
    let position_ms = at(100);
    let beyond = queue.control(PlaybackAction::Seek { position_ms }, s(14));
    assert_eq!((beyond, current(&queue)), (Ok(Outcome::Next), 2));
}

/// F544: after a piece skipped, by a jump to its end too, removed or given up,
/// the next one is asked for a second later.
#[test]
fn a_piece_waits_a_second_after_one_that_was_cut() {
    let cuts: [fn(&mut Queue) -> Outcome; 5] = [
        |queue| queue.control(PlaybackAction::Skip, s(20)).unwrap(),
        |queue| {
            let position_ms = at(100);
            let to_the_end = PlaybackAction::Seek { position_ms };
            queue.control(to_the_end, s(20)).unwrap()
        },
        |queue| queue.remove(|entry| entry.shown.entry_id.get() == 1, s(20)),
        |queue| says(queue, Sounded::Failed(CompanionFailure::Internal), 20),
        |queue| {
            assert_eq!(says(queue, Sounded::Dry, 19), Outcome::Current);
            queue.give_up(s(20))
        },
    ];
    for cut in cuts {
        let mut queue = heard();
        assert_eq!(cut(&mut queue), Outcome::Next);
        assert_eq!((current(&queue), cue(&queue).opens_at), (2, s(21)));
    }
}

/// F525: alone, the music waits where it is and goes on at a return, by itself
/// unless it was paused.
#[test]
fn an_empty_channel_holds_the_music() {
    let mut queue = heard();
    assert_eq!(queue.emptied(s(11)), Outcome::Current);
    assert_eq!(told(&queue, 20), (Waiting, 10));
    let held = cue(&queue);
    assert_eq!((held.motion, held.position), (Motion::Hold, s(10)));
    assert_eq!(queue.joined(s(20)), Outcome::Current);
    let back = cue(&queue);
    assert_eq!((back.motion, back.position), (Motion::Play, s(10)));
    assert_ne!(back.id(), held.id());
    assert_eq!(starts(&mut queue, 10, 21), Outcome::Current);
    // Another arrival cuts nothing.
    let order = cue(&queue);
    assert_eq!(queue.joined(s(22)), Outcome::Unchanged);
    assert_eq!(cue(&queue), order);
    let position_ms = at(12);
    let _ = queue.control(PlaybackAction::Pause { position_ms }, s(23));
    let _ = queue.emptied(s(24));
    let _ = queue.joined(s(25));
    assert_eq!(cue(&queue).motion, Motion::Hold);
    assert_eq!(told(&queue, 30), (Paused, 12));
}

/// F544: a piece that fails before it is heard says so in its note, and one
/// without a single frame too; the next one comes. One that breaks later was
/// heard: its note stays.
#[test]
fn a_piece_that_fails_is_skipped() {
    let broken = Sounded::Failed(CompanionFailure::YoutubeUnavailable);
    for what in [broken, Sounded::Over] {
        let mut queue = queue();
        assert_eq!(says(&mut queue, what, 3), Outcome::Next);
        assert_eq!(current(&queue), 2);
        assert_eq!(
            written(&mut queue),
            [Written::Note(1, PlaybackOutcome::Failed)]
        );
    }
    let mut queue = heard();
    assert_eq!(says(&mut queue, broken, 40), Outcome::Next);
    assert_eq!(written(&mut queue), []);
    // The last one: nothing is left.
    assert_eq!(says(&mut queue, broken, 41), Outcome::Next);
    assert_eq!(says(&mut queue, broken, 42), Outcome::Over);
}

/// While YouTube refuses the address of the program, nothing is skipped: the
/// queue waits where it is, and « Reprendre » tries again.
#[test]
fn a_refused_address_empties_no_queue() {
    let retry_in_ms = RetryDelay::new(600_000).unwrap();
    let refused = Sounded::Failed(CompanionFailure::AddressRefused { retry_in_ms });
    for mut queue in [queue(), heard()] {
        let _ = written(&mut queue);
        assert_eq!(says(&mut queue, refused, 11), Outcome::Current);
        let (state, position) = told(&queue, 900);
        assert_eq!((state, current(&queue)), (Paused, 1));
        assert_eq!(cue(&queue).motion, Motion::Hold);
        assert_eq!(queue.deadline(), None);
        assert_eq!(written(&mut queue), []);
        let position_ms = at(position);
        let resumed = queue.control(PlaybackAction::Resume { position_ms }, s(900));
        assert_eq!(resumed, Ok(Outcome::Current));
        assert_eq!(cue(&queue).motion, Motion::Play);
        assert_eq!(starts(&mut queue, position, 901), Outcome::Current);
        assert_eq!(told(&queue, 902), (Playing, position + 1));
    }
}
