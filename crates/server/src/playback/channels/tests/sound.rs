//! What the voice task is ordered to play, whatever changes the queues (F544).

use super::*;
use crate::voice::{Motion, SoundReport, Sounded};

pub(super) fn music_of(place: u64) -> Deck {
    let media = PlaybackMedia::Music;
    Deck {
        channel: channel(place),
        media,
    }
}

pub(super) fn song(requester: u64, place: u64) -> NewEntry {
    NewEntry {
        deck: music_of(place),
        ..new_entry(requester, place)
    }
}

/// Channel, piece and the one that follows, of each order; 0: none.
fn orders(playbacks: &mut Playbacks) -> Vec<(u64, u64, u64)> {
    let orders = playbacks.take_cues().into_iter();
    let shown = orders.map(|(channel, cue)| {
        let piece = cue.as_ref().map_or(0, |cue| cue.piece.entry.get());
        let next = cue.and_then(|cue| cue.next);
        (
            channel.get(),
            piece,
            next.map_or(0, |next| next.entry.get()),
        )
    });
    shown.collect()
}

/// Alice and Bob in channel 1, Carol in channel 2, a video in channel 1.
/// Orders go out for the music only, once each, when something of it changed.
#[test]
fn an_order_goes_out_when_what_plays_changes() {
    let mut playbacks = alice_launched();
    assert_eq!(orders(&mut playbacks), []);
    playbacks.add(song(ALICE, 1), s(0)).unwrap();
    playbacks.add(song(CAROL, 2), s(0)).unwrap();
    assert_eq!(orders(&mut playbacks), [(1, 2, 0), (2, 3, 0)]);
    assert_eq!(orders(&mut playbacks), [], "nothing new");

    playbacks.add(song(BOB, 1), s(1)).unwrap();
    assert_eq!(orders(&mut playbacks), [(1, 2, 4)]);
    playbacks.add(song(BOB, 1), s(1)).unwrap();
    assert_eq!(orders(&mut playbacks), [], "the next one is the same");
    playbacks
        .run(admin(CAROL), move_before(5, Some(4)), s(2))
        .unwrap();
    assert_eq!(orders(&mut playbacks), [(1, 2, 5)]);

    playbacks
        .run(member(ALICE), control(2, PlaybackAction::Skip), s(3))
        .unwrap();
    assert_eq!(orders(&mut playbacks), [(1, 5, 4)]);
    playbacks
        .run(admin(CAROL), Order::Stop(music_of(1)), s(4))
        .unwrap();
    assert_eq!(orders(&mut playbacks), [(1, 0, 0)]);
    assert_eq!(orders(&mut playbacks), []);
}

/// F525: nobody is left: the music waits, then ends.
#[test]
fn an_empty_channel_silences_its_music() {
    let mut playbacks = alice_launched();
    playbacks.add(song(CAROL, 2), s(0)).unwrap();
    let _ = playbacks.take_cues();
    playbacks.left(user(CAROL), s(5));
    let cues = playbacks.take_cues();
    let motion = cues[0].1.as_ref().map(|cue| cue.motion);
    assert_eq!((cues.len(), motion), (1, Some(Motion::Hold)));
    playbacks.expire(s(35));
    assert_eq!(orders(&mut playbacks), [(2, 0, 0)]);
}

/// What the voice task says goes to the music of its channel, not to the
/// video, nor to another channel.
#[test]
fn a_report_reaches_its_music() {
    let mut playbacks = alice_launched();
    playbacks.add(song(ALICE, 1), s(0)).unwrap();
    playbacks.add(song(CAROL, 2), s(0)).unwrap();
    let cues = playbacks.take_cues();
    let id = cues[0].1.as_ref().unwrap().id();
    let report = |place| SoundReport {
        channel: channel(place),
        id,
        at: s(1),
        what: Sounded::Started { position: s(0) },
    };
    let playing = |playbacks: &Playbacks| {
        let playing = playbacks.playing(s(2)).into_iter();
        let playing = playing.filter(|one| one.current.clock.state == PlaybackState::Playing);
        let heard = playing.map(|one| (one.channel_id.get(), one.media));
        heard.collect::<Vec<_>>()
    };
    playbacks.sounded(report(2));
    assert_eq!(playing(&playbacks), []);
    playbacks.sounded(report(1));
    assert_eq!(playing(&playbacks), [(1, PlaybackMedia::Music)]);
}
