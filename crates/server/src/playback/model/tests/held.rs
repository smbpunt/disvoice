//! Music held back: each passage from one state to another (F544, F549, F564),
//! as decided for the `0.14.0-beta.2`.

use disvoice_protocol::companion::CompanionFailure;
use disvoice_protocol::{PlaybackHold, RetryDelay};

use super::notes::{Written, written};
use super::sound::{cue, heard, queue, starts};
use super::*;
use crate::voice::{Motion, Sounded};
use PlaybackState::{Loading, Paused, Playing, Waiting};

const BROKEN: Sounded = Sounded::Failed(CompanionFailure::YoutubeUnavailable);

/// The program is gone since then.
fn absent(since: u64) -> Supply {
    Supply::Absent { since: s(since) }
}

/// YouTube refuses the address of the program until then.
fn refusing(until: u64) -> Supply {
    Supply::There {
        refused_until: Some(s(until)),
    }
}

fn refusal() -> Sounded {
    Sounded::Failed(CompanionFailure::AddressRefused {
        retry_in_ms: RetryDelay::new(600_000).unwrap(),
    })
}

/// The voice task says this of the last order, the program giving `supply`.
fn says(queue: &mut Queue, what: Sounded, now: u64, supply: Supply) -> Outcome {
    queue.sounded(cue(queue).id(), (what, s(now)), supply)
}

/// What holds the music back, as it is told.
fn hold(queue: &Queue, now: u64) -> Option<PlaybackHold> {
    queue.told(s(now)).hold
}

fn refused(seconds: u64) -> Option<PlaybackHold> {
    let retry_in_ms = RetryDelay::new(seconds * 1000).unwrap();
    Some(PlaybackHold::Refused { retry_in_ms })
}

const LOST: Option<PlaybackHold> = Some(PlaybackHold::Lost);
const READY: Option<PlaybackHold> = Some(PlaybackHold::Ready);

fn resume(position: u64) -> PlaybackAction {
    let position_ms = at(position);
    PlaybackAction::Resume { position_ms }
}

fn seek(position: u64) -> PlaybackAction {
    let position_ms = at(position);
    PlaybackAction::Seek { position_ms }
}

fn pause(position: u64) -> PlaybackAction {
    let position_ms = at(position);
    PlaybackAction::Pause { position_ms }
}

/// The first piece, refused at 11 s until 611 s, where it was: 10 s.
fn refused_queue() -> Queue {
    let mut queue = heard();
    let held = says(&mut queue, refusal(), 11, refusing(611));
    assert_eq!(held, Outcome::Current);
    queue
}

/// The first piece, cut at 11 s, where it was: 10 s. The program left at 1 s.
fn lost_queue() -> Queue {
    let mut queue = heard();
    assert_eq!(queue.supplied(absent(1), s(1)), Outcome::Unchanged);
    assert_eq!(told(&queue, 10), (Playing, 9), "what is there plays on");
    let cut = says(&mut queue, Sounded::Cut, 11, absent(1));
    assert_eq!(cut, Outcome::Current);
    queue
}

/// F564: refused while it loads, or in the middle, the piece keeps its place,
/// without a note, for as long as it takes; nothing is asked for it.
#[test]
fn a_refused_piece_waits_where_it_is() {
    for (mut queue, position) in [(queue(), 0), (heard(), 10)] {
        let _ = written(&mut queue);
        let held = says(&mut queue, refusal(), 11, refusing(611));
        assert_eq!(held, Outcome::Current);
        assert_eq!(told(&queue, 600), (Paused, position));
        assert_eq!(
            (hold(&queue, 11), hold(&queue, 311)),
            (refused(600), refused(300))
        );
        assert_eq!(cue(&queue).motion, Motion::Hold);
        assert_eq!(queue.deadline(), None, "the loading does not run out");
        assert_eq!((current(&queue), waiting(&queue)), (1, vec![2, 3]));
        assert_eq!(written(&mut queue), []);
    }
}

/// A piece whose turn comes during the wait is refused too, and does not go on
/// by itself.
#[test]
fn a_piece_whose_turn_comes_during_the_wait_is_refused() {
    let mut queue = heard();
    assert_eq!(
        says(&mut queue, Sounded::Over, 101, refusing(611)),
        Outcome::Next
    );
    assert_eq!(hold(&queue, 101), None, "it may be prepared");
    assert_eq!(
        says(&mut queue, Sounded::Cut, 101, refusing(611)),
        Outcome::Current
    );
    assert_eq!((current(&queue), hold(&queue, 111)), (2, refused(500)));
    assert_eq!(queue.supplied(THERE, s(611)), Outcome::Current);
    assert_eq!(
        (hold(&queue, 612), cue(&queue).motion),
        (READY, Motion::Hold)
    );
}

/// F564: the end of the wait never makes the music go on: someone resumes it,
/// and its sound is asked for again, in the same place.
#[test]
fn after_a_refusal_someone_resumes_the_music() {
    let mut queue = refused_queue();
    assert_eq!(queue.supplied(THERE, s(611)), Outcome::Current);
    assert_eq!(
        (hold(&queue, 4_000), told(&queue, 4_000)),
        (READY, (Paused, 10))
    );
    assert_eq!(cue(&queue).motion, Motion::Hold);
    assert_eq!(
        queue.supplied(THERE, s(700)),
        Outcome::Unchanged,
        "said once"
    );

    let before = cue(&queue).id();
    assert_eq!(queue.control(pause(10), s(700)), Ok(Outcome::Unchanged));
    assert_eq!(hold(&queue, 700), READY);
    assert_eq!(queue.control(seek(30), s(701)), Ok(Outcome::Current));
    assert_eq!(
        (hold(&queue, 702), told(&queue, 702)),
        (READY, (Paused, 30))
    );
    assert_eq!(queue.control(resume(30), s(703)), Ok(Outcome::Current));
    assert_eq!(
        (hold(&queue, 704), told(&queue, 704)),
        (None, (Loading, 30))
    );
    let again = cue(&queue);
    assert_eq!((again.motion, again.position), (Motion::Play, s(30)));
    assert_ne!(again.id(), before);
    assert_eq!(queue.deadline(), Some(s(703 + 330)), "from there on");
    assert_eq!(starts(&mut queue, 30, 705), Outcome::Current);
    assert_eq!(told(&queue, 706), (Playing, 31));
}

/// A refusal that is learnt once its wait is over: ready at once, and whoever
/// resumes it does not ask YouTube within the second.
#[test]
fn a_refusal_that_is_over_leaves_the_music_ready() {
    let mut queue = heard();
    assert_eq!(says(&mut queue, refusal(), 11, THERE), Outcome::Current);
    assert_eq!((hold(&queue, 11), current(&queue)), (READY, 1));
    assert_eq!(queue.control(resume(10), s(11)), Ok(Outcome::Current));
    assert_eq!(cue(&queue).opens_at, s(12));
}

/// Another channel is refused while this one is ready: it is no longer.
#[test]
fn a_new_refusal_holds_what_was_ready() {
    let mut queue = refused_queue();
    let _ = queue.supplied(THERE, s(611));
    assert_eq!(queue.supplied(refusing(2_500), s(700)), Outcome::Current);
    assert_eq!(hold(&queue, 700), refused(1_800));
    // Said again, by a program that knows better.
    assert_eq!(queue.supplied(refusing(2_400), s(700)), Outcome::Current);
    assert_eq!(hold(&queue, 700), refused(1_700));
}

/// F549: the advance plays on; empty, or if the piece was loading, it is lost.
#[test]
fn a_lost_program_holds_the_music_once_nothing_is_left() {
    let queue = lost_queue();
    assert_eq!((hold(&queue, 12), told(&queue, 500)), (LOST, (Paused, 10)));
    assert_eq!((cue(&queue).motion, queue.deadline()), (Motion::Hold, None));
    let mut queue = super::sound::queue();
    let _ = says(&mut queue, Sounded::Cut, 3, absent(3));
    assert_eq!((hold(&queue, 4), told(&queue, 4)), (LOST, (Paused, 0)));
}

/// F549: back within a minute of its loss, it goes on by itself, in the same
/// place; from a minute on, someone resumes it.
#[test]
fn a_short_loss_ends_by_itself() {
    let mut queue = lost_queue();
    assert_eq!(queue.supplied(THERE, s(60)), Outcome::Current);
    assert_eq!((hold(&queue, 60), told(&queue, 60)), (None, (Loading, 10)));
    let again = cue(&queue);
    assert_eq!((again.motion, again.position), (Motion::Play, s(10)));
    // It counts from the loss, at 1 s, not from the silence.
    let mut queue = lost_queue();
    assert_eq!(queue.supplied(THERE, s(61)), Outcome::Current);
    assert_eq!((hold(&queue, 61), told(&queue, 61)), (READY, (Paused, 10)));
    assert_eq!(queue.control(resume(10), s(300)), Ok(Outcome::Current));
    assert_eq!(told(&queue, 300), (Loading, 10));
}

/// F549: whatever happens to the program, a pause of someone stays theirs.
#[test]
fn a_paused_music_stays_paused() {
    let mut queue = heard();
    let _ = queue.control(pause(9), s(10));
    for supply in [absent(11), THERE, refusing(600), absent(700), THERE] {
        assert_eq!(queue.supplied(supply, s(20)), Outcome::Unchanged);
        assert_eq!((hold(&queue, 20), told(&queue, 20)), (None, (Paused, 9)));
    }
    assert_eq!(queue.control(resume(9), s(900)), Ok(Outcome::Current));
    assert_eq!(told(&queue, 900), (Loading, 9));
}

/// The program that comes back, or takes the place of another, has the last
/// word: refused if it still waits, whatever the loss; ready otherwise, even
/// after a few seconds, since a refusal never ends by itself.
#[test]
fn the_state_of_the_program_that_comes_back_wins() {
    let mut queue = lost_queue();
    assert_eq!(queue.supplied(refusing(400), s(20)), Outcome::Current);
    assert_eq!(hold(&queue, 100), refused(300));
    let _ = queue.supplied(THERE, s(400));
    assert_eq!(hold(&queue, 400), READY);

    // Replaced by another one, without a loss.
    let mut queue = refused_queue();
    assert_eq!(queue.supplied(THERE, s(20)), Outcome::Current);
    assert_eq!(hold(&queue, 20), READY);

    // Lost during the wait.
    for (back, expected) in [(refusing(611), refused(581)), (THERE, READY)] {
        let mut queue = refused_queue();
        assert_eq!(queue.supplied(absent(20), s(20)), Outcome::Current);
        assert_eq!(hold(&queue, 25), LOST);
        assert_eq!(queue.supplied(back, s(30)), Outcome::Current);
        assert_eq!(
            (hold(&queue, 30), told(&queue, 30)),
            (expected, (Paused, 10))
        );
    }
}

/// F523: pause, jump and resumption do nothing while the music is refused or
/// lost; a skip does.
#[test]
fn only_a_skip_acts_on_a_music_held_back() {
    for (queue, held) in [
        (refused_queue as fn() -> Queue, refused(599)),
        (lost_queue, LOST),
    ] {
        for action in [pause(5), seek(5), seek(100), resume(5)] {
            let mut queue = queue();
            let before = cue(&queue);
            assert_eq!(queue.control(action, s(12)), Ok(Outcome::Unchanged));
            assert_eq!((hold(&queue, 12), told(&queue, 12)), (held, (Paused, 10)));
            assert_eq!(cue(&queue), before);
        }
        let mut queue = queue();
        let skipped = queue.control(PlaybackAction::Skip, s(12));
        assert_eq!((skipped, current(&queue)), (Ok(Outcome::Next), 2));
        assert_eq!(hold(&queue, 12), None);
        assert_eq!(cue(&queue).opens_at, s(13));
    }
}

/// Skipped while the program is away, then back in time: the next one plays,
/// nobody has to resume it.
#[test]
fn a_piece_reached_during_a_loss_follows_the_same_rule() {
    for (back, expected) in [(60, None), (61, READY)] {
        let mut queue = lost_queue();
        let _ = queue.control(PlaybackAction::Skip, s(40));
        let _ = says(&mut queue, Sounded::Cut, 40, absent(1));
        assert_eq!((current(&queue), hold(&queue, 41)), (2, LOST));
        let _ = queue.supplied(THERE, s(back));
        assert_eq!(hold(&queue, back), expected);
    }
}

/// F525: held back or not, an empty channel loses its music after the grace; a
/// return in time finds it as it was.
#[test]
fn an_empty_channel_ends_a_music_held_back() {
    for (queue, held) in [
        (refused_queue as fn() -> Queue, refused(571)),
        (lost_queue, LOST),
    ] {
        let mut left = queue();
        let _ = left.emptied(s(20));
        assert_eq!(left.deadline(), Some(s(50)));
        assert_eq!(left.expire(s(50), THERE), Outcome::Over);
        let mut back = queue();
        let _ = back.emptied(s(20));
        assert_eq!(back.joined(s(40)), Outcome::Unchanged);
        assert_eq!((hold(&back, 40), told(&back, 40)), (held, (Paused, 10)));
    }
    // The program is back before anyone: the music waits for them only.
    let mut queue = lost_queue();
    let _ = queue.emptied(s(20));
    assert_eq!(queue.supplied(THERE, s(30)), Outcome::Current);
    assert_eq!((hold(&queue, 30), told(&queue, 30)), (None, (Waiting, 10)));
    assert_eq!(queue.joined(s(40)), Outcome::Current);
    assert_eq!(told(&queue, 40), (Loading, 10));
}

/// F544: the third piece in a row that fails for a reason that is not its own
/// keeps its place, without a note; so do those that fail after it.
#[test]
fn the_third_failure_in_a_row_stops_the_queue() {
    let general = [
        BROKEN,
        Sounded::Failed(CompanionFailure::Internal),
        Sounded::Failed(CompanionFailure::UnsupportedAudio),
        Sounded::Over,
    ];
    for what in general {
        let mut queue = queue();
        assert_eq!(says(&mut queue, what, 1, THERE), Outcome::Next);
        assert_eq!(says(&mut queue, BROKEN, 3, THERE), Outcome::Next);
        let failed = [1, 2].map(|id| Written::Note(id, PlaybackOutcome::Failed));
        assert_eq!(written(&mut queue)[0], failed[1]);
        assert_eq!(says(&mut queue, what, 5, THERE), Outcome::Current);
        assert_eq!((current(&queue), hold(&queue, 5)), (3, READY), "{what:?}");
        assert_eq!(written(&mut queue), []);
        // Tried again from scratch, a second later at least, and as many times
        // as asked.
        assert_eq!(queue.control(resume(0), s(5)), Ok(Outcome::Current));
        let again = cue(&queue);
        assert_eq!((again.opens_at, again.piece.attempt), (s(6), 1));
        assert_eq!(says(&mut queue, what, 7, THERE), Outcome::Current);
        assert_eq!((current(&queue), hold(&queue, 7)), (3, READY));
        // The one after it does not fare better: it stays too.
        queue.add(entry(4, 1)).unwrap();
        let _ = queue.control(PlaybackAction::Skip, s(8));
        assert_eq!(says(&mut queue, what, 9, THERE), Outcome::Current);
        assert_eq!((current(&queue), hold(&queue, 9)), (4, READY));
    }
}

/// F544: a piece that plays sets the count back to zero; one refused for a
/// reason of its own changes nothing to it.
#[test]
fn a_piece_that_plays_forgets_the_failures() {
    let mut queue = queue();
    for id in 4..=9 {
        queue.add(entry(id, 1)).unwrap();
    }
    let own = Sounded::Failed(CompanionFailure::NotFound);
    let _ = says(&mut queue, BROKEN, 1, THERE);
    let _ = says(&mut queue, BROKEN, 2, THERE);
    let _ = starts(&mut queue, 0, 3);
    let _ = says(&mut queue, BROKEN, 4, THERE);
    let _ = says(&mut queue, own, 5, THERE);
    let _ = says(&mut queue, BROKEN, 6, THERE);
    let _ = says(&mut queue, own, 7, THERE);
    assert_eq!((current(&queue), hold(&queue, 7)), (7, None));
    assert_eq!(says(&mut queue, BROKEN, 8, THERE), Outcome::Current);
    assert_eq!((current(&queue), hold(&queue, 8)), (7, READY));
}

/// F544: a sound that never comes counts as a failure; a third one during a
/// refusal waits for its end.
#[test]
fn a_loading_that_never_ends_counts_too() {
    let mut queue = queue();
    assert_eq!(queue.expire(s(330), THERE), Outcome::Next);
    assert_eq!(queue.expire(s(660), THERE), Outcome::Next);
    assert_eq!(queue.deadline(), Some(s(990)));
    assert_eq!(queue.expire(s(990), refusing(1_000)), Outcome::Current);
    assert_eq!((current(&queue), hold(&queue, 990)), (3, refused(10)));
    let _ = queue.supplied(THERE, s(1_000));
    assert_eq!(hold(&queue, 1_000), READY);
}
