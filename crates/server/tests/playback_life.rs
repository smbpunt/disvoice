//! Life of what a voice channel plays, against a real server whose playback
//! time is moved by hand (F525, F534): a video waits for a player, advances
//! while someone watches it, ends at the length its viewers tell, and the
//! next one follows.

mod common;
mod files_common;
mod note_common;
mod play_common;
mod preview_common;
mod raw_common;
mod youtube_common;

use disvoice_protocol::{
    ErrorCode, PlaybackAction, PlaybackEvent, PlaybackMedia, PlaybackOutcome, PlaybackQueueChange,
    PlaybackState, ServerMessage,
};
use note_common::{Wrote, is_note, next_wrote};
use play_common::{Bench, Shown, at, control, join, leave, playback_events, plays, unwatch, watch};

const WAITING: PlaybackState = PlaybackState::Waiting;
const LOADING: PlaybackState = PlaybackState::Loading;
const PLAYING: PlaybackState = PlaybackState::Playing;
const PAUSED: PlaybackState = PlaybackState::Paused;

/// F534: nobody opens it for an hour: it waits at its start, nothing is
/// skipped.
#[tokio::test]
async fn an_unwatched_video_waits_and_nothing_is_skipped() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    assert_eq!(bench.launch(&mut alice, "un").await, Ok(0));
    assert_eq!(bench.launch(&mut alice, "deux").await, Ok(1));
    let before = bench.state(salon).await;
    assert_eq!(before.at(), (WAITING, 0));
    bench.advance(3600).await;
    let after = bench.state(salon).await;
    assert_eq!(after, before);
    assert_eq!(after.titles(), ["un", "deux"]);
    bench.server.shutdown().await;
}

/// F534: everyone stops watching, then one comes back: it goes on from where
/// it was, not from where it would be.
#[tokio::test]
async fn it_goes_on_from_where_the_last_viewer_left_it() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let entry = bench.play(&mut alice, salon, ("un", 600)).await;
    watch(&mut bob, entry).await.unwrap();
    plays(&mut bob, entry, 600, 3).await.unwrap();
    bench.advance(100).await;
    unwatch(&mut alice, entry).await.unwrap();
    assert_eq!(bench.state(salon).await.at(), (PLAYING, 100));
    bench.advance(20).await;
    unwatch(&mut bob, entry).await.unwrap();
    assert_eq!(bench.state(salon).await.at(), (WAITING, 120));
    bench.advance(5000).await;
    assert_eq!(bench.state(salon).await.at(), (WAITING, 120));

    watch(&mut bob, entry).await.unwrap();
    assert_eq!(bench.state(salon).await.at(), (LOADING, 120));
    // An advertisement: a minute without playing.
    bench.advance(60).await;
    plays(&mut bob, entry, 600, 121).await.unwrap();
    bench.advance(9).await;
    assert_eq!(bench.state(salon).await.at(), (PLAYING, 130));
    bench.server.shutdown().await;
}

/// F534: the length of an advertisement, corrected by the same player: the
/// entry ends at the right one, then the next one waits for its viewers.
#[tokio::test]
async fn a_wrong_length_is_corrected_and_the_end_passes_on() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let entry = bench.play(&mut alice, salon, ("un", 15)).await;
    assert_eq!(bench.launch(&mut alice, "deux").await, Ok(1));
    bench.advance(10).await;
    plays(&mut alice, entry, 200, 1).await.unwrap();
    bench.advance(189).await;
    let shown = bench.state(salon).await;
    assert_eq!((shown.at(), shown.id()), ((PLAYING, 199), entry));
    let length = shown.current.unwrap().entry.duration_ms;
    assert_eq!(length.map(|length| length.get()), Some(200_000));

    bench.advance(1).await;
    let shown = bench.state(salon).await;
    assert_eq!((shown.at(), shown.titles()), ((WAITING, 0), vec!["deux"]));
    let next = shown.id();
    watch(&mut alice, next).await.unwrap();
    plays(&mut alice, next, 30, 0).await.unwrap();
    bench.advance(30).await;
    // Told by itself, without any request to wake the server up.
    let over = |message: &_| {
        matches!(message, ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
            channel_id, media: PlaybackMedia::Video, current: None }) if *channel_id == salon)
    };
    bench.root.wait_for(over).await;
    let over = bench.state(salon).await;
    assert_eq!((over.current, over.waiting), (None, vec![]));
    bench.server.shutdown().await;
}

/// F534: a player that never says that it plays: it stays there, whatever the
/// time, and the first one that really plays starts it.
#[tokio::test]
async fn an_endless_loading_neither_advances_nor_skips() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    bench.launch(&mut alice, "un").await.unwrap();
    let entry = bench.state(salon).await.id();
    watch(&mut alice, entry).await.unwrap();
    bench.advance(3 * 3600).await;
    let shown = bench.state(salon).await;
    assert_eq!((shown.at(), shown.id()), ((LOADING, 0), entry));
    watch(&mut bob, entry).await.unwrap();
    plays(&mut bob, entry, 60, 2).await.unwrap();
    assert_eq!(bench.state(salon).await.at(), (PLAYING, 2));
    bench.server.shutdown().await;
}

/// F525: an empty channel keeps everything for 30 seconds; a return in time
/// finds it, a later one finds nothing.
#[tokio::test]
async fn an_empty_channel_waits_for_a_return() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let entry = bench.play(&mut alice, salon, ("un", 600)).await;
    bench.launch(&mut alice, "deux").await.unwrap();
    bench.advance(10).await;
    leave(&mut alice).await;
    bench.advance(29).await;
    let shown = bench.state(salon).await;
    assert_eq!(shown.at(), (WAITING, 10));
    join(&mut alice, salon).await.unwrap();
    bench.advance(100).await;
    let shown = bench.state(salon).await;
    assert_eq!(shown.at(), (WAITING, 10));
    assert_eq!(shown.titles(), ["un", "deux"]);
    watch(&mut alice, entry).await.unwrap();
    plays(&mut alice, entry, 600, 10).await.unwrap();
    bench.advance(5).await;
    assert_eq!(bench.state(salon).await.at(), (PLAYING, 15));

    // Paused before the departure, it is still so after the return.
    let position_ms = at(15);
    let pause = PlaybackAction::Pause { position_ms };
    control(&mut alice, entry, pause).await.unwrap();
    leave(&mut alice).await;
    bench.advance(20).await;
    join(&mut alice, salon).await.unwrap();
    assert_eq!(bench.state(salon).await.at(), (PAUSED, 15));

    leave(&mut alice).await;
    bench.advance(30).await;
    let over = bench.state(salon).await;
    assert_eq!((over.current, over.waiting), (None, vec![]));
    join(&mut alice, salon).await.unwrap();
    assert_eq!(bench.launch(&mut alice, "trois").await, Ok(0));
    bench.server.shutdown().await;
}

/// F525: a connection that is lost leaves the channel like a departure.
#[tokio::test]
async fn a_lost_connection_stops_the_video_of_who_watched_alone() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let _bob = bench.seated("bob", salon).await;
    bench.play(&mut alice, salon, ("un", 600)).await;
    bench.advance(40).await;
    let id = alice.user_id;
    drop(alice);
    let gone = |message: &_| {
        matches!(message, ServerMessage::UserDisconnected { user_id, .. }
            if *user_id == id)
    };
    bench.root.wait_for(gone).await;
    assert_eq!(bench.state(salon).await.at(), (WAITING, 40));
    bench.advance(3600).await;
    assert_eq!(bench.state(salon).await.at(), (WAITING, 40));
    bench.server.shutdown().await;
}

/// F539: a video leaves its note as soon as it is its turn, watched or not,
/// once, in the text channel where it was asked for.
#[tokio::test]
async fn a_video_leaves_its_note_when_its_turn_comes() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut reader = bench.member("bob").await;
    let mut alice = bench.seated("alice", salon).await;
    for title in ["jamais vue", "vue"] {
        bench.launch(&mut alice, title).await.unwrap();
    }
    let launched = |title: &str| Wrote::Left(title.to_owned(), PlaybackOutcome::Launched);
    let (wrote, note) = next_wrote(&mut reader).await;
    assert_eq!(wrote, launched("jamais vue"));
    assert_eq!(note.author_id, alice.user_id);
    assert_eq!(note.channel_id, bench.channel("général"));
    assert_eq!(bench.noted(salon).await, note.id);
    let told = bench.told(&mut reader).await;
    assert!(!told.iter().any(is_note), "not its turn yet: {told:?}");

    let first = bench.state(salon).await.id();
    let skipped = control(&mut alice, first, PlaybackAction::Skip).await;
    assert_eq!(skipped, Ok(()));
    let (wrote, note) = next_wrote(&mut reader).await;
    assert_eq!(wrote, launched("vue"));
    assert_eq!(bench.noted(salon).await, note.id);

    // Watched, left, watched again: still the same one.
    let entry = bench.state(salon).await.id();
    for length in [600, 601] {
        watch(&mut alice, entry).await.unwrap();
        plays(&mut alice, entry, length, 0).await.unwrap();
        unwatch(&mut alice, entry).await.unwrap();
    }
    let skipped = control(&mut alice, entry, PlaybackAction::Skip).await;
    assert_eq!(skipped, Ok(()));
    assert_eq!(watch(&mut alice, entry).await, Ok::<(), ErrorCode>(()));
    // The notes are written in order: nothing came between these two.
    bench.launch(&mut alice, "repère").await.unwrap();
    assert_eq!(next_wrote(&mut reader).await.0, launched("repère"));
    bench.server.shutdown().await;
}

/// F525: nothing is kept after a restart: neither what plays, nor what waits.
#[tokio::test]
async fn nothing_is_kept_after_a_restart() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let entry = bench.play(&mut alice, salon, ("un", 600)).await;
    assert_eq!(bench.launch(&mut alice, "deux").await, Ok(1));
    assert_eq!(bench.state(salon).await.titles(), ["un", "deux"]);

    let mut bench = bench.restart().await;
    assert_eq!(bench.channel("salon"), salon);
    assert_eq!(
        bench.both(salon).await,
        [Shown::default(), Shown::default()]
    );
    let mut bob = bench.seated("bob", salon).await;
    assert_eq!(bob.server.playbacks, []);
    let told = bench.told(&mut bob).await;
    let empty = |event: &&PlaybackEvent| match event {
        PlaybackEvent::PlaybackChanged { current, .. } => current.is_none(),
        PlaybackEvent::PlaybackQueueChanged {
            change: PlaybackQueueChange::Replaced { entries },
            ..
        } => entries.as_slice().is_empty(),
        _ => false,
    };
    assert!(playback_events(&told).iter().all(empty), "{told:?}");
    // The identifiers start again: "trois" takes the one of "un".
    assert_eq!(watch(&mut bob, entry).await, Ok(()), "gone: no effect");
    assert_eq!(bench.launch(&mut bob, "trois").await, Ok(0));
    let shown = bench.state(salon).await;
    assert_eq!((shown.titles(), shown.at()), (vec!["trois"], (WAITING, 0)));
    bench.server.shutdown().await;
}
