//! What the music program gives, for the music of every channel at once (F549,
//! F564). What it does to one queue is tested in `model::tests::held`.

use disvoice_protocol::PlaybackHold;

use super::sound::{music_of, song};
use super::*;
use crate::voice::{SoundReport, Sounded};

const THERE: Supply = Supply::There {
    refused_until: None,
};

fn absent(since: u64) -> Supply {
    Supply::Absent { since: s(since) }
}

fn refusing(until: u64) -> Supply {
    Supply::There {
        refused_until: Some(s(until)),
    }
}

/// A video of Alice in channel 1, that plays, and one that waits; music 2 and
/// 3 of Alice and 4 of Bob there, music 5 of Carol in channel 2.
fn music_everywhere() -> Playbacks {
    let mut playbacks = alice_launched();
    playbacks.supplied(THERE, s(0));
    for (requester, place) in [(ALICE, 1), (ALICE, 1), (BOB, 1), (CAROL, 2)] {
        playbacks.add(song(requester, place), s(0)).unwrap();
    }
    playbacks.add(new_entry(BOB, 1), s(0)).unwrap();
    let played = Played {
        length: PlaybackDuration::new(3_600_000).unwrap(),
        position: PlaybackPosition::new(0).unwrap(),
    };
    let entry_id = id(1);
    for order in [watch(1), Order::Plays { entry_id, played }] {
        playbacks.run(member(ALICE), order, s(0)).unwrap();
    }
    let _ = playbacks.take_untold();
    playbacks
}

/// What the voice task says of the music of this channel.
fn says(playbacks: &mut Playbacks, place: u64, what: Sounded, at: u64) {
    let id = playbacks.queues[&music_of(place)].cue().unwrap().id();
    let (channel, at) = (channel(place), s(at));
    let report = SoundReport {
        channel,
        id,
        at,
        what,
    };
    playbacks.sounded(report);
}

/// What holds back the music of channels 1 and 2.
fn holds(playbacks: &Playbacks, now: u64) -> [Option<PlaybackHold>; 2] {
    [1, 2].map(|place| playbacks.queues[&music_of(place)].told(s(now)).hold)
}

/// What is told of the videos of channel 1.
fn video(playbacks: &Playbacks, now: u64) -> (ServerMessage, Vec<ServerMessage>) {
    let current = playbacks.current_message(videos_of(1), s(now));
    (current, playbacks.queue_messages(videos_of(1)))
}

/// F549: after ten minutes without a program, not before, all the music goes
/// at once, what a person paused too, with one notice in each channel. The
/// videos go on, and nothing is left to wait for.
#[test]
fn ten_minutes_without_a_program_end_all_the_music() {
    let mut playbacks = music_everywhere();
    let pause = PlaybackAction::Pause {
        position_ms: PlaybackPosition::new(0).unwrap(),
    };
    let paused = playbacks.run(member(CAROL), control(5, pause), s(50));
    assert_eq!(paused, Ok(()));
    playbacks.supplied(absent(100), s(100));
    says(&mut playbacks, 1, Sounded::Cut, 100);
    assert_eq!(holds(&playbacks, 100), [Some(PlaybackHold::Lost), None]);
    let _ = playbacks.take_untold();
    assert_eq!(playbacks.deadline(), Some(s(700)));
    playbacks.expire(s(699));
    assert!(silent(&mut playbacks));

    let before = video(&playbacks, 700);
    playbacks.expire(s(700));
    assert_eq!(entries(&playbacks), [(1, 1), (1, 6)]);
    assert_eq!(video(&playbacks, 700), before);
    let untold = playbacks.take_untold();
    let stopped = untold.stopped.iter();
    let stopped: Vec<_> = stopped
        .map(|(channel, removed)| (channel.get(), removed.get()))
        .collect();
    assert_eq!(stopped, [(1, 3), (2, 1)]);
    assert_eq!(untold.current, [music_of(1), music_of(2)].into());
    assert!(untold.notes.is_empty(), "{:?}", untold.notes);
    assert_eq!(playbacks.deadline(), Some(s(3_600)), "that of the video");
    playbacks.expire(s(2_000));
    assert!(silent(&mut playbacks), "said once");
}

/// F549: back in time, or nothing left to give up: no notice.
#[test]
fn no_notice_without_music_to_give_up() {
    let mut playbacks = music_everywhere();
    playbacks.supplied(absent(100), s(100));
    for place in [1, 2] {
        says(&mut playbacks, place, Sounded::Cut, 100);
    }
    playbacks.supplied(THERE, s(699));
    assert_eq!(holds(&playbacks, 699), [Some(PlaybackHold::Ready); 2]);
    playbacks.expire(s(3_000));
    assert_eq!(entries(&playbacks).len(), 6);

    playbacks.supplied(absent(3_100), s(3_100));
    for place in [1, 2] {
        let stop = Order::Stop(music_of(place));
        playbacks.run(admin(CAROL), stop, s(3_200)).unwrap();
    }
    let _ = playbacks.take_untold();
    playbacks.expire(s(3_599));
    playbacks.expire(s(3_500 + 600));
    assert_eq!(playbacks.take_untold().stopped, []);
}

/// F564: a refusal ends for every channel at the same time; it holds only what
/// had to be asked for, and never a video.
#[test]
fn a_refusal_is_that_of_every_channel() {
    let mut playbacks = music_everywhere();
    says(&mut playbacks, 2, Sounded::Started { position: s(0) }, 1);
    let _ = playbacks.take_untold();
    let before = video(&playbacks, 20);
    playbacks.supplied(refusing(620), s(20));
    assert!(silent(&mut playbacks), "nothing had to be asked for");
    says(&mut playbacks, 1, Sounded::Cut, 20);
    let retry_in_ms = disvoice_protocol::RetryDelay::new(600_000).unwrap();
    let refused = Some(PlaybackHold::Refused { retry_in_ms });
    assert_eq!(holds(&playbacks, 20), [refused, None]);
    says(&mut playbacks, 2, Sounded::Cut, 20);
    assert_eq!(holds(&playbacks, 20), [refused; 2]);
    assert_eq!(video(&playbacks, 20), before);

    let _ = playbacks.take_untold();
    assert_eq!(playbacks.deadline(), Some(s(620)));
    playbacks.expire(s(619));
    assert!(silent(&mut playbacks));
    playbacks.expire(s(620));
    assert_eq!(holds(&playbacks, 620), [Some(PlaybackHold::Ready); 2]);
    let told = playbacks.take_untold();
    assert_eq!(told.current, [music_of(1), music_of(2)].into());
    assert!(told.queues.is_empty() && told.stopped.is_empty());
}

/// F525, F541: held back, the music still ends with its channel empty, and
/// with the right to play it.
#[test]
fn a_music_held_back_ends_as_any_other() {
    for supply in [absent(100), refusing(700)] {
        let mut playbacks = music_everywhere();
        playbacks.supplied(supply, s(100));
        for place in [1, 2] {
            says(&mut playbacks, place, Sounded::Cut, 100);
        }
        playbacks.left(user(CAROL), s(110));
        playbacks.expire(s(139));
        assert_eq!(entries(&playbacks).len(), 6);
        playbacks.expire(s(140));
        assert!(!entries(&playbacks).contains(&(2, 5)));
        playbacks.remove(&HashSet::from([id(2), id(3), id(4)]), s(150));
        assert_eq!(entries(&playbacks), [(1, 1), (1, 6)]);
        assert_eq!(playbacks.take_untold().stopped, []);
    }
}
