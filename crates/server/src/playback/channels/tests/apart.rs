//! The music and the videos of a channel, apart: what happens to one leaves
//! the other as it was, and nobody is told anything of it (F519, F521, F524).

use std::collections::BTreeSet;

use disvoice_protocol::{ChannelPlayback, PlaybackQueue, PlaybackSpeed};

use super::PlaybackMedia::{Music, Video};
use super::*;

fn deck(media: PlaybackMedia) -> Deck {
    Deck {
        channel: channel(1),
        media,
    }
}

fn other(media: PlaybackMedia) -> PlaybackMedia {
    match media {
        Music => Video,
        Video => Music,
    }
}

fn entry(media: PlaybackMedia, requester: u64) -> NewEntry {
    NewEntry {
        deck: deck(media),
        ..new_entry(requester, 1)
    }
}

/// Alice and Bob in channel 1, Carol in channel 2. Video 1 plays since 0,
/// watched by Alice, for 100 s; videos 3 and 5 wait. Music 2 loads since 0;
/// music 4 and 6 wait. Bob asked for 5 and 6, Alice for the others.
fn both() -> Playbacks {
    let mut playbacks = alice_launched();
    for (media, requester) in [
        (Music, ALICE),
        (Video, ALICE),
        (Music, ALICE),
        (Video, BOB),
        (Music, BOB),
    ] {
        playbacks.add(entry(media, requester), s(0)).unwrap();
    }
    for order in [watch(1), plays(1)] {
        playbacks.run(member(ALICE), order, s(0)).unwrap();
    }
    let _ = playbacks.take_untold();
    playbacks
}

/// First entry of each kind in [`both`], and the next ones.
fn numbers(media: PlaybackMedia) -> [u64; 3] {
    match media {
        Music => [2, 4, 6],
        Video => [1, 3, 5],
    }
}

/// The current entry as it is told at `now`, and the queue as its messages
/// rebuild it.
fn told(playbacks: &Playbacks, media: PlaybackMedia, now: u64) -> (ServerMessage, Vec<u64>) {
    let messages = playbacks.queue_messages(deck(media)).into_iter();
    let queue = messages.fold(PlaybackQueue::default(), |queue, message| match message {
        ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
            media: of, change, ..
        }) => {
            assert_eq!(of, media);
            queue.changed(change)
        }
        other => panic!("{other:?}"),
    });
    let entries = queue.as_slice().iter();
    let queue = entries.map(|entry| entry.entry_id.get()).collect();
    (playbacks.current_message(deck(media), s(now)), queue)
}

/// Current entry, then those that wait.
fn listed(playbacks: &Playbacks, media: PlaybackMedia) -> Vec<u64> {
    let (current, waiting) = told(playbacks, media, 0);
    let current = plays_there(&current).1;
    current.into_iter().chain(waiting).collect()
}

/// What a `playback_changed` says.
fn plays_there(message: &ServerMessage) -> (Deck, Option<u64>) {
    let ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
        channel_id: channel,
        media,
        current,
    }) = message
    else {
        panic!("{message:?}")
    };
    let entry = current.as_ref().map(|current| current.entry.entry_id.get());
    let media = *media;
    let channel = *channel;
    (Deck { channel, media }, entry)
}

/// What a request of someone changes, for the kind it is about.
type Act = fn(PlaybackMedia) -> (Asker, Order);

fn seconds(seconds: u64) -> PlaybackPosition {
    PlaybackPosition::new(seconds * 1000).unwrap()
}

fn on_current(media: PlaybackMedia, action: PlaybackAction) -> (Asker, Order) {
    (member(ALICE), control(numbers(media)[0], action))
}

/// Every action, and the ranks of the entries it leaves.
const ACTS: [(&str, Act, &[usize]); 9] = [
    (
        "pause",
        |media| {
            let position_ms = seconds(20);
            on_current(media, PlaybackAction::Pause { position_ms })
        },
        &[0, 1, 2],
    ),
    (
        "seek",
        |media| {
            let position_ms = seconds(50);
            on_current(media, PlaybackAction::Seek { position_ms })
        },
        &[0, 1, 2],
    ),
    (
        "past the end",
        |_| {
            let position_ms = seconds(100);
            on_current(Video, PlaybackAction::Seek { position_ms })
        },
        &[1, 2],
    ),
    (
        "skip",
        |media| on_current(media, PlaybackAction::Skip),
        &[1, 2],
    ),
    (
        "remove",
        |media| {
            let entry = numbers(media)[1];
            (member(ALICE), control(entry, PlaybackAction::Remove))
        },
        &[0, 2],
    ),
    (
        "move",
        |media| {
            let [_, second, third] = numbers(media);
            (admin(CAROL), move_before(third, Some(second)))
        },
        &[0, 2, 1],
    ),
    (
        "clear one's own",
        |media| (member(BOB), Order::Clear(deck(media))),
        &[0, 1],
    ),
    (
        "clear",
        |media| (admin(CAROL), Order::Clear(deck(media))),
        &[0],
    ),
    (
        "stop",
        |media| (admin(CAROL), Order::Stop(deck(media))),
        &[],
    ),
];

/// F521, F523, F524: every action on one, by a member or an admin, leaves the
/// other where it was, its clock and its queue included, and only the one that
/// changed is told.
#[test]
fn every_action_on_one_leaves_the_other_unchanged() {
    for media in [Music, Video] {
        for (name, act, left) in ACTS {
            // Only a video has a length here, that its viewer told.
            if (name, media) == ("past the end", Music) {
                continue;
            }
            let mut playbacks = both();
            let before = told(&playbacks, other(media), 20);
            let (asker, order) = act(media);
            assert_eq!(playbacks.run(asker, order, s(20)), Ok(()), "{name}");
            only_told(&mut playbacks, media, name);
            let after = told(&playbacks, other(media), 20);
            assert_eq!(after, before, "{name} on {media:?}");
            let left: Vec<u64> = left.iter().map(|rank| numbers(media)[*rank]).collect();
            assert_eq!(listed(&playbacks, media), left, "{name} on {media:?}");
        }
    }
}

/// Something is to be told, of this kind only.
fn only_told(playbacks: &mut Playbacks, media: PlaybackMedia, name: &str) {
    let untold = playbacks.take_untold();
    let decks = untold.current.iter().chain(untold.queues.keys());
    let decks: BTreeSet<Deck> = decks.copied().collect();
    assert_eq!(decks, [deck(media)].into(), "{name} on {media:?}");
}

/// F521, F523: `resume` and the speed, which need another state first.
#[test]
fn going_on_or_faster_leaves_the_other_unchanged() {
    for media in [Music, Video] {
        let mut playbacks = both();
        for one in [Music, Video] {
            let position_ms = seconds(20);
            let (asker, order) = on_current(one, PlaybackAction::Pause { position_ms });
            playbacks.run(asker, order, s(20)).unwrap();
        }
        let _ = playbacks.take_untold();
        let before = told(&playbacks, other(media), 20);
        let position_ms = seconds(20);
        let (asker, order) = on_current(media, PlaybackAction::Resume { position_ms });
        playbacks.run(asker, order, s(30)).unwrap();
        only_told(&mut playbacks, media, "resume");
        assert_eq!(told(&playbacks, other(media), 40), before, "still paused");
    }
    let mut playbacks = both();
    let before = told(&playbacks, Music, 20);
    let speed = PlaybackSpeed::Double;
    let (asker, order) = on_current(Video, PlaybackAction::SetSpeed { speed });
    playbacks.run(asker, order, s(20)).unwrap();
    only_told(&mut playbacks, Video, "speed");
    assert_eq!(told(&playbacks, Music, 20), before);
}

/// F521: the end of a video, one that is refused, and a piece of music whose
/// sound does not come: the queue goes on, not the other.
#[test]
fn an_end_or_a_failure_of_one_leaves_the_other_unchanged() {
    let mut playbacks = both();
    let before = told(&playbacks, Music, 20);
    playbacks.run(member(ALICE), blocked(1), s(20)).unwrap();
    only_told(&mut playbacks, Video, "refused");
    assert_eq!(told(&playbacks, Music, 20), before);
    assert_eq!(listed(&playbacks, Video), [3, 5]);

    // Nobody waits for its sound while it is paused.
    let mut playbacks = both();
    let position_ms = seconds(0);
    let (asker, pause) = on_current(Music, PlaybackAction::Pause { position_ms });
    playbacks.run(asker, pause, s(20)).unwrap();
    let _ = playbacks.take_untold();
    let before = told(&playbacks, Music, 100);
    assert_eq!(playbacks.deadline(), Some(s(100)));
    playbacks.expire(s(100));
    only_told(&mut playbacks, Video, "end");
    assert_eq!(told(&playbacks, Music, 100), before);
    assert_eq!(listed(&playbacks, Video), [3, 5]);

    let mut playbacks = both();
    // A longer video, which still plays by then.
    let played = Played {
        length: PlaybackDuration::new(1_000_000).unwrap(),
        position: seconds(20),
    };
    let entry_id = id(1);
    let longer = Order::Plays { entry_id, played };
    playbacks.run(member(ALICE), longer, s(20)).unwrap();
    let _ = playbacks.take_untold();
    let before = told(&playbacks, Video, 330);
    assert_eq!(playbacks.deadline(), Some(s(330)));
    playbacks.expire(s(330));
    only_told(&mut playbacks, Music, "failed");
    assert_eq!(told(&playbacks, Video, 330), before);
    assert_eq!(listed(&playbacks, Music), [4, 6]);
    assert_eq!(listed(&playbacks, Video), [1, 3, 5]);
}

/// F521: nothing waiting of one kind starts when the other is over.
#[test]
fn the_last_of_one_kind_starts_nothing_of_the_other() {
    let mut playbacks = open_playbacks();
    playbacks.seated(who(ALICE), (channel(1), false), s(0));
    for media in [Music, Video, Video] {
        playbacks.add(entry(media, ALICE), s(0)).unwrap();
    }
    playbacks
        .run(admin(CAROL), Order::Stop(deck(Music)), s(1))
        .unwrap();
    assert_eq!(listed(&playbacks, Music), [0; 0]);
    assert_eq!(listed(&playbacks, Video), [2, 3]);
}

/// F519, F521: each has its own places, and its own share for each person: one
/// that is full takes nothing from the other.
#[test]
fn a_launch_joins_its_own_queue() {
    let mut playbacks = open_playbacks();
    playbacks.seated(who(ALICE), (channel(1), false), s(0));
    let _ = playbacks.take_untold();
    for media in [Music, Video] {
        let mut place = 0;
        let full = loop {
            match playbacks.add(entry(media, ALICE), s(0)) {
                Ok(got) => assert_eq!(got.get(), place),
                Err(full) => break full,
            }
            only_told(&mut playbacks, media, "launch");
            place += 1;
        };
        assert_eq!(full, AddRefusal::Full(QueueFull));
        assert_eq!(place, 100, "{media:?}");
    }
}

/// F541: the entries that are no longer allowed go from both.
#[test]
fn what_is_no_longer_allowed_leaves_both() {
    let mut playbacks = both();
    playbacks.remove(&[2, 3, 6].map(id).into(), s(1));
    assert_eq!(listed(&playbacks, Music), [4]);
    assert_eq!(listed(&playbacks, Video), [1, 5]);
}

mod seats;
