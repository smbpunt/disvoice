//! What the entries write in the chat, and when (F539, F563).

use disvoice_protocol::PlaybackNote;

use super::*;
use crate::playback::reports::{
    Finding::{Blocked, Live},
    Word::Decides,
};

/// What is written of an entry.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Written {
    /// Its note, which says this.
    Note(u64, PlaybackOutcome),
    /// Its note now says this.
    Corrected(u64, PlaybackOutcome),
}

use Written::{Corrected, Note};

/// Everything written since the last call, in order.
pub(super) fn written(queue: &mut Queue) -> Vec<Written> {
    let one = |order| match order {
        NoteOrder::Leave {
            launch,
            origin,
            note: PlaybackNote::Entry(note),
        } => {
            let general = ChannelId::new(1).unwrap();
            assert!(
                [1, 2]
                    .map(|id| NoteOrigin::new(user(id), general))
                    .contains(&origin)
            );
            Note(launch.get(), note.outcome)
        }
        NoteOrder::Leave { note, .. } => panic!("note of an entry expected: {note:?}"),
        NoteOrder::Correct { entry_id, outcome } => Corrected(entry_id.get(), outcome),
    };
    queue.take_notes().map(one).collect()
}

/// F539: as soon as it is its turn, watched or not; once, whatever is done with
/// it afterwards.
#[test]
fn a_video_leaves_its_note_when_its_turn_comes() {
    let mut queue = queue();
    assert_eq!(written(&mut queue), [Note(1, PlaybackOutcome::Launched)]);
    let _ = queue.watch(user(1), s(0));
    let _ = plays(&mut queue, 1, 100, 0, 1);
    let position_ms = at(3);
    let _ = queue.control(PlaybackAction::Pause { position_ms }, s(3));
    let _ = queue.control(PlaybackAction::Resume { position_ms }, s(4));
    assert_eq!(written(&mut queue), []);
    let _ = queue.control(PlaybackAction::Skip, s(5));
    assert_eq!(written(&mut queue), [Note(2, PlaybackOutcome::Launched)]);
    // Removed before its turn, an entry leaves nothing.
    let _ = queue.remove_waiting(|_| true);
    assert_eq!(queue.control(PlaybackAction::Skip, s(6)), Ok(Outcome::Over));
    assert_eq!(written(&mut queue), []);
}

/// F539, F544: a piece of music leaves none as long as it does not play.
#[test]
fn music_leaves_no_note_before_it_plays() {
    let mut queue = music(entry(1, 1));
    queue.add(entry(2, 1)).unwrap();
    let _ = queue.control(PlaybackAction::Pause { position_ms: at(3) }, s(1));
    let _ = queue.control(PlaybackAction::Skip, s(2));
    assert_eq!(written(&mut queue), []);
    queue.current.clock.enter(PlaybackState::Playing, s(3));
    assert_eq!(written(&mut queue), [Note(2, PlaybackOutcome::Launched)]);
    assert_eq!(written(&mut queue), []);
}

/// F539: refused after its turn came, its note is corrected, before the next
/// one leaves its own.
#[test]
fn a_late_refusal_corrects_the_note() {
    let mut queue = queue();
    let _ = written(&mut queue);
    for (id, finding, outcome) in [
        (1, Blocked, PlaybackOutcome::Blocked),
        (2, Live, PlaybackOutcome::Live),
    ] {
        let _ = queue.watch(user(9), s(id));
        let _ = queue.refused(user(9), (finding, Decides), s(id));
        let next = Note(id + 1, PlaybackOutcome::Launched);
        assert_eq!(written(&mut queue), [Corrected(id, outcome), next]);
    }
}

/// F539: refused by who is left once someone really watched it, it was played:
/// its note stays as it is.
#[test]
fn a_video_that_played_keeps_its_note() {
    let mut queue = queue();
    let _ = written(&mut queue);
    let _ = queue.watch(user(1), s(0));
    let _ = plays(&mut queue, 1, 100, 0, 0);
    let _ = queue.watch(user(9), s(3));
    let refused = queue.refused(user(9), (Blocked, Decides), s(4));
    assert_eq!(refused, Ok(Outcome::Next));
    assert_eq!(written(&mut queue), [Note(2, PlaybackOutcome::Launched)]);
}

/// F563: the entries of a playlist leave nothing, even refused; they all carry
/// the message of the playlist, and the others do not.
#[test]
fn the_entries_of_a_playlist_share_its_note() {
    let of_playlist = |id| Entry {
        launch: PlaybackEntryId::new(1).unwrap(),
        trace: Trace::Settled,
        ..entry(id, 1)
    };
    let mut queue = videos(of_playlist(1));
    queue.add(of_playlist(2)).unwrap();
    queue.add(entry(3, 1)).unwrap();
    let message = MessageId::new(7).unwrap();
    assert!(!queue.noted(PlaybackEntryId::new(2).unwrap(), message));
    assert_eq!(queue.told(s(0)).note, None);
    assert!(queue.noted(PlaybackEntryId::new(1).unwrap(), message));
    let mut wrote = Vec::new();
    for expected in [Some(message), Some(message), None] {
        assert_eq!(queue.told(s(1)).note, expected);
        wrote.extend(written(&mut queue));
        let _ = queue.watch(user(9), s(1));
        let _ = queue.refused(user(9), (Blocked, Decides), s(1));
    }
    wrote.extend(written(&mut queue));
    let launched = Note(3, PlaybackOutcome::Launched);
    let refused = Corrected(3, PlaybackOutcome::Blocked);
    assert_eq!(wrote, [launched, refused]);
}
