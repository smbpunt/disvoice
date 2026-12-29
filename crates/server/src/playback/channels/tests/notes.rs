//! What is written in the chat of the entries and of the playlists, and the
//! number that comes back (F539, F563).

use disvoice_protocol::PlaybackNote;

use super::*;

fn message(id: u64) -> MessageId {
    MessageId::new(id).unwrap()
}

/// Number told with the current video of channel 1.
fn note_told(playbacks: &Playbacks) -> Option<MessageId> {
    let playing = playbacks.playing(s(0));
    playing[0].current.note
}

/// What was left since the last call: by which entry, and how many were added
/// if it is a playlist.
fn left(playbacks: &mut Playbacks) -> Vec<(u64, Option<u64>)> {
    let notes = playbacks.take_untold().notes.into_iter();
    let one = |(_, order)| match order {
        NoteOrder::Leave { launch, note, .. } => {
            let added = match note {
                PlaybackNote::Entry(_) => None,
                PlaybackNote::Playlist(note) => Some(note.added.get()),
            };
            (launch.get(), added)
        }
        NoteOrder::Correct { .. } => panic!("nothing is refused here"),
    };
    notes.map(one).collect()
}

/// F539, F543: the number is told to those who see the channel, while its entry
/// plays; written too late, or that of another one, it changes nothing.
#[test]
fn the_number_of_the_note_is_told_with_its_entry() {
    let mut playbacks = alice_launched();
    playbacks.add(new_entry(BOB, 1), s(0)).unwrap();
    let _ = playbacks.take_untold();
    playbacks.noted(id(9), message(5));
    assert!(silent(&mut playbacks));
    playbacks.noted(id(1), message(7));
    assert_eq!(playbacks.take_untold().current, [videos_of(1)].into());
    assert_eq!(note_told(&playbacks), Some(message(7)));

    let skip = control(1, PlaybackAction::Skip);
    playbacks.run(member(ALICE), skip, s(1)).unwrap();
    assert_eq!(left(&mut playbacks), [(2, None)]);
    assert_eq!(note_told(&playbacks), None, "its own is not written yet");
    playbacks.noted(id(1), message(7));
    assert!(silent(&mut playbacks), "too late");
}

/// F563: one note for the whole playlist, as soon as it is added, with what the
/// queue took; its entries carry its number, wherever they are moved, and leave
/// nothing when their turn comes.
#[test]
fn a_playlist_leaves_one_note() {
    let mut playbacks = alice_launched();
    let entries = || vec![new_entry(ALICE, 1); 150];
    let added = playbacks.add_playlist(entries(), s(0)).unwrap();
    assert_eq!((added.position.get(), added.count.get()), (1, 99));
    assert_eq!(left(&mut playbacks), [(2, Some(99))]);
    let full = playbacks.add_playlist(entries(), s(0));
    assert!(full.is_err());
    assert_eq!(left(&mut playbacks), []);

    playbacks.noted(id(1), message(7));
    playbacks.noted(id(2), message(8));
    let to_the_top = move_before(100, Some(2));
    playbacks.run(admin(BOB), to_the_top, s(1)).unwrap();
    for played in [1, 100, 2] {
        let expected = message(if played == 1 { 7 } else { 8 });
        assert_eq!(note_told(&playbacks), Some(expected), "{played}");
        let skip = control(played, PlaybackAction::Skip);
        playbacks.run(member(ALICE), skip, s(1)).unwrap();
    }
    assert_eq!(left(&mut playbacks), []);
}
