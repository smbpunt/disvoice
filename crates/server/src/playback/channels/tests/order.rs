//! The order of a queue, changed by an admin (F562).

use disvoice_protocol::PlaybackQueueChange::{self, Moved};

use super::*;

/// Alice and Bob in channel 1, Carol in channel 2, who has video 5 there. In
/// channel 1, video 1 plays, 2, 3 and 4 wait: Alice asked for them all.
fn four() -> Playbacks {
    let mut playbacks = alice_launched();
    for _ in 0..3 {
        playbacks.add(new_entry(ALICE, 1), s(0)).unwrap();
    }
    playbacks.add(new_entry(CAROL, 2), s(0)).unwrap();
    let _ = playbacks.take_untold();
    playbacks
}

/// Entries of channel 1, the current one first.
fn here(playbacks: &Playbacks) -> Vec<u64> {
    let all = entries(playbacks).into_iter();
    all.filter_map(|(place, entry)| (place == 1).then_some(entry))
        .collect()
}

/// What is told of the videos of channel 1, and of nothing else.
fn told(playbacks: &mut Playbacks) -> Vec<PlaybackQueueChange> {
    let mut untold = playbacks.take_untold();
    assert_eq!(untold.current, [].into());
    let changes = untold.queues.remove(&videos_of(1));
    assert!(untold.queues.is_empty());
    changes.map(|changes| changes.told()).unwrap_or_default()
}

/// F562: before another one or at the end, by an admin, who may be elsewhere;
/// told in one difference.
#[test]
fn an_admin_changes_the_order() {
    for (entry, before, left) in [
        (4, Some(2), [1, 4, 2, 3]),
        (4, Some(3), [1, 2, 4, 3]),
        (2, Some(4), [1, 3, 2, 4]),
        (2, None, [1, 3, 4, 2]),
    ] {
        for asker in [admin(ALICE), admin(CAROL), admin(9)] {
            let mut playbacks = four();
            let order = move_before(entry, before);
            assert_eq!(playbacks.run(asker, order, s(1)), Ok(()));
            assert_eq!(here(&playbacks), left, "{entry} before {before:?}");
            let moved = Moved {
                entry_id: id(entry),
                before: before.map(id),
            };
            assert_eq!(told(&mut playbacks), [moved]);
        }
    }
}

/// F562: a member changes nothing, not even the order of what they asked for;
/// they are not told whether these entries exist.
#[test]
fn a_member_does_not_change_the_order() {
    let mut playbacks = four();
    for asker in [member(ALICE), member(BOB), member(CAROL), member(9)] {
        for (entry, before) in [(4, Some(2)), (2, None), (1, None), (99, Some(98))] {
            let order = move_before(entry, before);
            assert_eq!(playbacks.run(asker, order, s(1)), FORBIDDEN);
        }
    }
    assert!(silent(&mut playbacks));
    assert_eq!(here(&playbacks), [1, 2, 3, 4]);
}

/// F562: what plays does not move, and nothing moves before it, before an
/// entry of another queue, before one that left, or before itself; an entry
/// already in its place does not either.
#[test]
fn a_move_that_makes_no_sense_changes_nothing() {
    let mut playbacks = four();
    let music = Deck {
        media: PlaybackMedia::Music,
        ..videos_of(1)
    };
    for _ in 0..2 {
        let entry = NewEntry {
            deck: music,
            ..new_entry(BOB, 1)
        };
        playbacks.add(entry, s(0)).unwrap();
    }
    // Music 6 plays, 7 waits.
    let _ = playbacks.take_untold();
    let before = entries(&playbacks);
    for (entry, neighbour) in [
        (1, None),
        (1, Some(3)),
        (3, Some(1)),
        // In the other queue of the channel, in that of another channel.
        (3, Some(7)),
        (3, Some(6)),
        (7, Some(3)),
        (3, Some(5)),
        (3, Some(99)),
        (99, Some(3)),
        (99, None),
        (3, Some(3)),
        (3, Some(4)),
        (4, None),
        (7, None),
    ] {
        let order = move_before(entry, neighbour);
        assert_eq!(playbacks.run(admin(CAROL), order, s(1)), Ok(()));
        assert!(silent(&mut playbacks), "{entry} before {neighbour:?}");
        assert_eq!(entries(&playbacks), before, "{entry} before {neighbour:?}");
    }
}

/// F562: the queue changes while an admin drags a line: the neighbour they aim
/// at plays or left, or the line did; the others stay as they are.
#[test]
fn a_queue_that_changes_meanwhile_is_left_as_it_is() {
    for (meanwhile, entry, before) in [
        (control(1, PlaybackAction::Skip), 4, Some(2)),
        (control(2, PlaybackAction::Remove), 4, Some(2)),
        (control(4, PlaybackAction::Remove), 4, Some(2)),
        (Order::Clear(videos_of(1)), 4, Some(2)),
        (Order::Stop(videos_of(1)), 4, None),
    ] {
        let mut playbacks = four();
        playbacks.run(admin(CAROL), meanwhile, s(1)).unwrap();
        let _ = playbacks.take_untold();
        let left = here(&playbacks);
        let order = move_before(entry, before);
        assert_eq!(playbacks.run(admin(CAROL), order, s(2)), Ok(()));
        assert_eq!(here(&playbacks), left);
        assert!(silent(&mut playbacks));
    }
}

/// F519, F562: from the last place of a full queue to the first one in a single
/// change; a queue cleared or filled takes a message for fifty entries.
#[test]
fn a_long_queue_is_changed_in_a_few_messages() {
    let mut playbacks = open_playbacks();
    for id in [ALICE, BOB] {
        playbacks.seated(who(id), (channel(1), false), s(0));
    }
    let hundred = |requester| vec![new_entry(requester, 1); 100];
    playbacks.add_playlist(hundred(ALICE), s(0)).unwrap();
    let _ = playbacks.take_untold();
    let added = playbacks.add_playlist(hundred(BOB), s(0)).unwrap();
    assert_eq!((added.position.get(), added.count.get()), (100, 100));
    assert_eq!(told(&mut playbacks).len(), 2);

    let to_the_top = move_before(200, Some(2));
    playbacks.run(admin(CAROL), to_the_top, s(1)).unwrap();
    assert_eq!(told(&mut playbacks).len(), 1);
    let left = here(&playbacks);
    assert_eq!((left.len(), &left[..3]), (200, &[1, 200, 2][..]));

    let clear = Order::Clear(videos_of(1));
    playbacks.run(member(BOB), clear.clone(), s(1)).unwrap();
    assert_eq!(told(&mut playbacks).len(), 2);
    playbacks.run(admin(CAROL), clear, s(1)).unwrap();
    assert_eq!(told(&mut playbacks).len(), 2);
    assert_eq!(here(&playbacks), [1]);
}
