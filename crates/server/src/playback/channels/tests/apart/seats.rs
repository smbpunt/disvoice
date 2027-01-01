//! Who comes, goes, or has their view refreshed, for the music and the videos
//! of a channel together (F74, F525, F543).

use super::*;

/// State and position, in seconds, of what plays.
fn states(playbacks: &Playbacks, now: u64) -> Vec<(PlaybackMedia, PlaybackState, u64)> {
    let playing = playbacks.playing(s(now)).into_iter();
    let state = |one: ChannelPlayback| {
        let clock = one.current.clock;
        (one.media, clock.state, clock.position_ms.get() / 1000)
    };
    playing.map(state).collect()
}

/// F525: both wait while the channel is empty, and go on together for whoever
/// comes back in time, each where it was.
#[test]
fn an_empty_channel_holds_both_for_a_return() {
    use PlaybackState::{Loading, Playing, Waiting};
    let mut playbacks = both();
    playbacks.left(user(ALICE), s(10));
    playbacks.left(user(BOB), s(10));
    let gone = playbacks.take_untold();
    assert_eq!(gone.current, [deck(Music), deck(Video)].into());
    let held = states(&playbacks, 39);
    assert_eq!(held, [(Music, Waiting, 0), (Video, Waiting, 10)]);
    assert_eq!(playbacks.deadline(), Some(s(40)));
    playbacks.expire(s(39));
    playbacks.seated(who(ALICE), (channel(1), false), s(39));
    playbacks.run(member(ALICE), watch(1), s(39)).unwrap();
    let played = Played {
        length: PlaybackDuration::new(1_000_000).unwrap(),
        position: seconds(10),
    };
    let entry_id = id(1);
    let plays = Order::Plays { entry_id, played };
    playbacks.run(member(ALICE), plays, s(39)).unwrap();
    let found = states(&playbacks, 49);
    assert_eq!(found, [(Music, Loading, 0), (Video, Playing, 20)]);
    // The patience for the sound starts again with the loading.
    assert_eq!(playbacks.deadline(), Some(s(39 + 330)));
    assert_eq!(listed(&playbacks, Music), [2, 4, 6]);
    assert_eq!(listed(&playbacks, Video), [1, 3, 5]);
}

/// F525: one of the two that someone paused still is after a return; both are
/// over after thirty seconds.
#[test]
fn an_empty_channel_ends_both() {
    use PlaybackState::{Paused, Waiting};
    let mut playbacks = both();
    let position_ms = seconds(5);
    let (asker, pause) = on_current(Music, PlaybackAction::Pause { position_ms });
    playbacks.run(asker, pause, s(20)).unwrap();
    playbacks.left(user(BOB), s(20));
    playbacks.left(user(ALICE), s(20));
    playbacks.seated(who(ALICE), (channel(1), false), s(45));
    let found = states(&playbacks, 45);
    assert_eq!(found, [(Music, Paused, 5), (Video, Waiting, 20)]);

    playbacks.left(user(ALICE), s(60));
    let _ = playbacks.take_untold();
    playbacks.expire(s(89));
    assert_eq!(entries(&playbacks).len(), 6);
    playbacks.expire(s(90));
    assert_eq!(entries(&playbacks), []);
    let over = playbacks.take_untold();
    assert_eq!(over.current, [deck(Music), deck(Video)].into());
    assert!(over.queues.keys().eq(&over.current));
    assert_eq!(playbacks.deadline(), None);
}

/// F74, F521: one of the two stops between the state that a `view_refreshed`
/// carries and what follows it: its end is told, and the other as it is now.
/// What this state held nothing of is not told.
#[test]
fn one_that_stops_during_a_refreshed_view_is_denied_alone() {
    for media in [Music, Video] {
        let mut playbacks = both();
        playbacks.add(new_entry(CAROL, 2), s(0)).unwrap();
        let state = playbacks.playing(s(5)).into_iter();
        let held = state.map(|one| Deck {
            channel: one.channel_id,
            media: one.media,
        });
        let held: Vec<Deck> = held.collect();
        assert_eq!(held, [deck(Music), deck(Video), videos_of(2)]);
        playbacks
            .run(admin(CAROL), Order::Stop(deck(media)), s(6))
            .unwrap();
        let _ = playbacks.take_untold();
        playbacks.tell_all(user(BOB), held);
        let untold = playbacks.take_untold();
        let [(to, decks)] = &untold.all[..] else {
            panic!("{untold:?}")
        };
        assert_eq!(*to, user(BOB));
        let told = decks.iter().map(|deck| {
            let message = playbacks.current_message(*deck, s(7));
            plays_there(&message)
        });
        let mut told: Vec<_> = told.collect();
        assert_eq!(told.pop(), Some((videos_of(2), Some(7))));
        let left = |one| (one != media).then_some(numbers(one)[0]);
        let expected = [Music, Video].map(|one| (deck(one), left(one)));
        assert_eq!(told, expected, "{media:?} stopped");
    }
}

/// F519, F543: whoever arrives is told both, each queue whole, in one state.
#[test]
fn an_arrival_learns_both() {
    let mut playbacks = both();
    for requester in (3..10).flat_map(|user| [user; 20]) {
        playbacks.seated(who(requester), (channel(1), false), s(0));
        playbacks.add(entry(Music, requester), s(0)).unwrap();
    }
    let told = playbacks.whole(channel(1), s(1));
    let current: Vec<_> = told[..2].iter().map(plays_there).collect();
    assert_eq!(current, [(deck(Music), Some(2)), (deck(Video), Some(1))]);
    // 142 pieces of music in 3 messages, 2 videos in one.
    assert_eq!(told.len(), 2 + 3 + 1);
    assert_eq!(listed(&playbacks, Music).len(), 143);
    // Nothing plays elsewhere: both are said to be over.
    let told = playbacks.whole(channel(3), s(1));
    let current: Vec<_> = told[..2].iter().map(|told| plays_there(told).1).collect();
    assert_eq!((current, told.len()), (vec![None, None], 4));
}
