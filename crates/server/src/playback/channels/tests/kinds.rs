//! Music and videos of a channel, still in one queue, but announced and
//! emptied apart (F519, F524).

use disvoice_protocol::PlaybackQueue;

use super::PlaybackMedia::{Music, Video};
use super::*;

/// What these `playback_changed` say, in their order.
pub(super) fn plays(messages: &[ServerMessage]) -> Vec<(PlaybackMedia, Option<u64>)> {
    let changed = messages.iter().filter_map(|message| match message {
        ServerMessage::Playback(PlaybackEvent::PlaybackChanged { media, current, .. }) => {
            let entry = current.as_ref().map(|current| &current.entry);
            Some((*media, entry.map(|entry| entry.entry_id.get())))
        }
        _ => None,
    });
    changed.collect()
}

fn entry(media: PlaybackMedia, requester: u64) -> NewEntry {
    NewEntry {
        media,
        ..new_entry(requester, 1)
    }
}

/// Alice and Bob in channel 1: video 1 plays; music 2, video 3 and music 4
/// wait. Bob asked for 3 and 4.
fn mixed() -> Playbacks {
    let mut playbacks = alice_launched();
    for (media, requester) in [(Music, ALICE), (Video, BOB), (Music, BOB)] {
        playbacks.add(entry(media, requester), s(0)).unwrap();
    }
    let _ = playbacks.take_untold();
    playbacks
}

/// The kinds whose current entry, then whose queue, are to be told.
fn untold(playbacks: &mut Playbacks) -> (Vec<PlaybackMedia>, Vec<PlaybackMedia>) {
    let untold = playbacks.take_untold();
    let kinds = |queues: BTreeSet<(ChannelId, PlaybackMedia)>| {
        let kinds = queues.into_iter().map(|(place, media)| {
            assert_eq!(place, channel(1));
            media
        });
        kinds.collect()
    };
    (kinds(untold.current), kinds(untold.queues))
}

/// The queue of this kind, as its messages rebuild it.
fn queue(playbacks: &Playbacks, media: PlaybackMedia) -> Vec<u64> {
    let messages = playbacks.queue_messages((channel(1), media)).into_iter();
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
    entries.map(|entry| entry.entry_id.get()).collect()
}

/// F519: only the kind that changed is told, at a launch too.
#[test]
fn a_launch_is_told_for_its_kind_only() {
    let mut playbacks = Playbacks::default();
    playbacks.seated(who(ALICE), channel(1), s(0));
    playbacks.seated(who(BOB), channel(1), s(0));
    let _ = playbacks.take_untold();
    playbacks.add(entry(Music, ALICE), s(0)).unwrap();
    assert_eq!(untold(&mut playbacks), (vec![Music], vec![Music]));
    playbacks.add(entry(Video, ALICE), s(0)).unwrap();
    assert_eq!(untold(&mut playbacks), (vec![], vec![Video]));
    playbacks.add(entry(Music, ALICE), s(0)).unwrap();
    assert_eq!(untold(&mut playbacks), (vec![], vec![Music]));
    assert_eq!(queue(&playbacks, Music), [3]);
    assert_eq!(queue(&playbacks, Video), [2]);
}

/// From a video to a music: what plays is said before what plays no more, and
/// the queue the music leaves is told.
#[test]
fn what_starts_is_told_before_what_ends() {
    let mut playbacks = mixed();
    let skip = |entry| control(entry, PlaybackAction::Skip);
    playbacks.run(admin(CAROL), skip(1), s(1)).unwrap();
    let changed = playbacks.take_untold();
    let both = [(channel(1), Music), (channel(1), Video)];
    assert_eq!(changed.current, both.into());
    assert_eq!(changed.queues, both.into());
    let messages = |playbacks: &Playbacks| {
        let messages = playbacks.current_messages(both, s(1)).into_iter();
        plays(&messages.map(|(_, message)| message).collect::<Vec<_>>())
    };
    assert_eq!(messages(&playbacks), [(Music, Some(2)), (Video, None)]);
    playbacks.run(admin(CAROL), skip(2), s(2)).unwrap();
    assert_eq!(messages(&playbacks), [(Video, Some(3)), (Music, None)]);
    assert_eq!(queue(&playbacks, Music), [4]);
    assert_eq!(queue(&playbacks, Video), [0; 0]);
}

/// F524: `clear` acts on what waits of its kind only.
#[test]
fn clearing_one_kind_leaves_the_other() {
    let mut playbacks = mixed();
    let clear = |media| Order::Clear {
        channel: channel(1),
        media,
    };
    playbacks.run(member(BOB), clear(Music), s(1)).unwrap();
    assert_eq!(untold(&mut playbacks), (vec![], vec![Music]));
    assert_eq!(queue(&playbacks, Music), [2], "only their own");
    assert_eq!(queue(&playbacks, Video), [3]);
    playbacks.run(admin(CAROL), clear(Music), s(1)).unwrap();
    assert_eq!(entries(&playbacks), [(1, 1), (1, 3)]);
}

/// F524: `stop` ends its kind, the current entry included; the other one goes
/// on, or begins.
#[test]
fn stopping_one_kind_leaves_the_other() {
    let stop = |media| Order::Stop {
        channel: channel(1),
        media,
    };
    let mut playbacks = mixed();
    playbacks.run(admin(CAROL), stop(Music), s(1)).unwrap();
    assert_eq!(untold(&mut playbacks), (vec![], vec![Music]));
    assert_eq!(entries(&playbacks), [(1, 1), (1, 3)]);

    let mut playbacks = mixed();
    playbacks.run(admin(CAROL), stop(Video), s(1)).unwrap();
    let both = vec![Music, Video];
    assert_eq!(untold(&mut playbacks), (both.clone(), both));
    assert_eq!(entries(&playbacks), [(1, 2), (1, 4)]);
    playbacks.run(admin(CAROL), stop(Music), s(1)).unwrap();
    assert_eq!(entries(&playbacks), []);
    assert_eq!(untold(&mut playbacks), (vec![Music], vec![Music]));
}

/// F525: the queue lost by an empty channel is told whole, the kind that did
/// not play too.
#[test]
fn an_empty_channel_ends_both_kinds() {
    let mut playbacks = mixed();
    playbacks.left(user(ALICE), s(1));
    playbacks.left(user(BOB), s(1));
    let _ = playbacks.take_untold();
    playbacks.expire(s(31));
    assert_eq!(entries(&playbacks), []);
    assert_eq!(untold(&mut playbacks), (vec![Video], vec![Music, Video]));
}

/// F519, F543: whoever arrives is told both kinds, each queue whole, in one
/// state.
#[test]
fn an_arrival_learns_both_kinds() {
    let mut playbacks = mixed();
    for requester in (3..10).flat_map(|user| [user; 20]) {
        playbacks.seated(who(requester), channel(1), s(0));
        playbacks.add(entry(Music, requester), s(0)).unwrap();
    }
    let told = playbacks.whole(channel(1), s(1));
    let current = plays(&told);
    assert_eq!(current, [(Video, Some(1)), (Music, None)]);
    // 142 pieces of music in 3 messages, 1 video in one.
    assert_eq!(told.len(), current.len() + 3 + 1);
    assert_eq!(queue(&playbacks, Music).len(), 142);
}
