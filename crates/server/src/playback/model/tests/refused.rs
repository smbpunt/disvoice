//! A video that the players refuse, and what follows (F536, F539).

use super::*;
use Finding::{Blocked, Live};
use Word::{Counts, Decides};

fn refuses(queue: &mut ChannelQueue, who: u64, word: Word) -> Result<Outcome, ErrorCode> {
    queue.refused(user(who), (Blocked, word), s(5))
}

fn outcome(queue: &mut ChannelQueue) -> Option<PlaybackOutcome> {
    queue.take_note().map(|(_, note)| outcome_of(note))
}

/// Nobody's word decides: one of two changes nothing; the second one passes
/// to the next entry, and the note says why, once.
#[test]
fn all_those_who_watch_pass_it() {
    let mut queue = queue();
    for who in [2, 3] {
        let _ = queue.watch(user(who), s(1));
    }
    assert_eq!(refuses(&mut queue, 2, Counts), Ok(Outcome::Unchanged));
    assert_eq!(refuses(&mut queue, 2, Counts), Ok(Outcome::Unchanged));
    assert_eq!((current(&queue), outcome(&mut queue)), (1, None));
    assert_eq!(refuses(&mut queue, 3, Counts), Ok(Outcome::Next));
    assert_eq!(current(&queue), 2);
    let (origin, note) = queue.take_note().unwrap();
    assert_eq!(origin, NoteOrigin::new(user(1), ChannelId::new(1).unwrap()));
    assert_eq!(outcome_of(note), PlaybackOutcome::Blocked);
    assert_eq!(outcome(&mut queue), None);
    assert_eq!(told(&queue, 9), (PlaybackState::Waiting, 0));
}

/// The word of the requester or of an admin is enough, whoever plays it; one
/// who does not watch says nothing.
#[test]
fn one_who_decides_passes_it_alone() {
    let mut queue = playing();
    assert_eq!(outcome(&mut queue), Some(PlaybackOutcome::Launched));
    let refused = refuses(&mut queue, 2, Decides);
    assert_eq!(refused, Err(ErrorCode::InvalidState));
    let _ = queue.watch(user(2), s(3));
    let live = queue.refused(user(2), (Live, Decides), s(4));
    assert_eq!(live, Ok(Outcome::Next));
    assert_eq!(outcome(&mut queue), None, "it already left its note");
}

/// The departure of those who played it leaves only those who cannot; their
/// player hidden for a moment does not: it waits for them where it was.
#[test]
fn a_departure_can_pass_it() {
    let mut queue = playing();
    let _ = queue.watch(user(2), s(3));
    assert_eq!(refuses(&mut queue, 2, Counts), Ok(Outcome::Unchanged));
    assert_eq!(told(&queue, 6), (PlaybackState::Playing, 6));
    assert_eq!(queue.unwatch(user(3), s(6)), Outcome::Unchanged);
    assert_eq!(queue.unwatch(user(1), s(6)), Outcome::Current);
    assert_eq!(told(&queue, 60), (PlaybackState::Waiting, 6));
    let _ = queue.watch(user(1), s(60));
    let _ = plays(&mut queue, 1, 100, 6, 61);
    assert_eq!(told(&queue, 62), (PlaybackState::Playing, 7));
    let _ = queue.unwatch(user(1), s(62));
    assert_eq!(queue.departed(user(1), s(63)), Outcome::Next);
    assert_eq!(current(&queue), 2);
    // The last one leaves instead: nobody refuses it any more.
    let _ = queue.watch(user(2), s(7));
    let _ = queue.watch(user(3), s(7));
    let _ = refuses(&mut queue, 2, Counts);
    let _ = queue.unwatch(user(2), s(8));
    let _ = queue.unwatch(user(3), s(8));
    assert_eq!((current(&queue), waiting(&queue)), (2, vec![3]));
}

/// The last of the queue leaves its note before the queue is dropped.
#[test]
fn the_last_entry_leaves_its_note_too() {
    let mut queue = ChannelQueue::starting(video(1, 1), s(0));
    let _ = queue.watch(user(1), s(1));
    let live = queue.refused(user(1), (Live, Decides), s(2));
    assert_eq!(live, Ok(Outcome::Over));
    assert_eq!(outcome(&mut queue), Some(PlaybackOutcome::Live));
}

/// A player that refuses no longer plays; once it does, its refusal is
/// forgotten.
#[test]
fn a_player_that_plays_after_all_refuses_no_more() {
    let mut queue = playing();
    let _ = queue.watch(user(2), s(3));
    assert_eq!(refuses(&mut queue, 1, Counts), Ok(Outcome::Current));
    assert_eq!(told(&queue, 9), (PlaybackState::Loading, 5));
    assert_eq!(plays(&mut queue, 1, 100, 5, 9), Ok(Outcome::Current));
    assert_eq!(told(&queue, 10), (PlaybackState::Playing, 6));
    assert_eq!(refuses(&mut queue, 2, Counts), Ok(Outcome::Unchanged));
    assert_eq!(current(&queue), 1);
}

/// Music has no player, so nobody to refuse it.
#[test]
fn music_is_never_refused() {
    let mut queue = ChannelQueue::starting(entry(PlaybackMedia::Music, 1, 1), s(0));
    let refused = refuses(&mut queue, 1, Decides);
    assert_eq!(refused, Err(ErrorCode::InvalidState));
}

/// F549: a piece whose sound does not come is given up after a while, however
/// often someone moves in it; it says so once.
#[test]
fn music_that_does_not_load_is_given_up() {
    let mut queue = ChannelQueue::starting(entry(PlaybackMedia::Music, 1, 1), s(0));
    queue.add(video(2, 1)).unwrap();
    let position_ms = at(3);
    let moved = queue.control(PlaybackAction::Seek { position_ms }, s(20));
    assert_eq!(moved, Ok(Outcome::Current));
    assert_eq!(queue.deadline(), Some(s(30)));
    assert_eq!(queue.expire(s(30)), Outcome::Next);
    assert_eq!(outcome(&mut queue), Some(PlaybackOutcome::Failed));
    assert_eq!(outcome(&mut queue), None);
    assert_eq!((current(&queue), queue.deadline()), (2, None));
}
