//! A video that YouTube refuses to play, or a live stream found in the player
//! (F520, F536, F539), against a real server: who makes the queue go on, and
//! the only note it leaves.

mod common;
mod files_common;
mod note_common;
mod play_common;
mod preview_common;
mod raw_common;
mod youtube_common;

use disvoice_protocol::{
    ErrorCode, MessageContent, PlaybackEntryId, PlaybackOutcome, PlaybackReport, PlaybackState,
    ServerMessage,
};
use files_common::Session;
use note_common::{is_note, next_note};
use play_common::{Bench, join, leave, plays, report, unwatch, watch};

const BLOCKED: PlaybackReport = PlaybackReport::Blocked;
const LIVE: PlaybackReport = PlaybackReport::Live;
const INVALID: Result<(), ErrorCode> = Err(ErrorCode::InvalidState);

/// Alice launched "un", then "deux", in "salon"; bob and carol are there too.
/// The three of them watch "un", that nobody plays yet.
async fn three_watch() -> (Bench, [Session; 3], PlaybackEntryId) {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let mut carol = bench.seated("carol", salon).await;
    for title in ["un", "deux"] {
        bench.launch(&mut alice, title).await.unwrap();
    }
    let entry = bench.state(salon).await.id();
    for session in [&mut alice, &mut bob, &mut carol] {
        watch(session, entry).await.unwrap();
    }
    (bench, [alice, bob, carol], entry)
}

/// Titles of "salon", the current one first.
async fn titles(bench: &mut Bench) -> Vec<String> {
    let salon = bench.channel("salon");
    let shown = bench.state(salon).await;
    shown.titles().into_iter().map(str::to_owned).collect()
}

/// Title and outcome of the next note.
async fn left(session: &mut Session) -> (String, PlaybackOutcome) {
    let MessageContent::Playback(note) = next_note(session).await.content else {
        unreachable!()
    };
    let (title, outcome) = note_common::left(&note);
    (title.to_owned(), outcome)
}

/// F536: refused for one of three, then for two, it goes on for the last one;
/// refused for all three, it passes, and the note says why.
#[tokio::test]
async fn it_passes_once_all_those_who_watch_refuse_it() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut others = Vec::new();
    for nickname in ["bob", "carol", "dave"] {
        others.push(bench.seated(nickname, salon).await);
    }
    for title in ["un", "deux"] {
        bench.launch(&mut alice, title).await.unwrap();
    }
    let entry = bench.state(salon).await.id();
    for session in &mut others {
        watch(session, entry).await.unwrap();
    }
    let [bob, carol, dave] = &mut others[..] else {
        unreachable!()
    };
    report(bob, entry, BLOCKED).await.unwrap();
    plays(carol, entry, 600, 0).await.unwrap();
    // Said twice, it weighs once.
    report(dave, entry, BLOCKED).await.unwrap();
    report(dave, entry, BLOCKED).await.unwrap();
    assert_eq!(titles(&mut bench).await, ["un", "deux"]);
    assert_eq!(bench.state(salon).await.at().0, PlaybackState::Playing);
    assert_eq!(
        left(&mut alice).await,
        ("un".into(), PlaybackOutcome::Launched)
    );

    report(carol, entry, BLOCKED).await.unwrap();
    let shown = bench.state(salon).await;
    assert_eq!(shown.titles(), ["deux"]);
    assert_eq!(shown.at(), (PlaybackState::Waiting, 0));
    let told = bench.told(&mut alice).await;
    assert!(!told.iter().any(is_note), "a single note: {told:?}");

    // Never played by anyone, the second one says why it was passed.
    let entry = shown.id();
    for session in [&mut *bob, &mut *dave] {
        watch(session, entry).await.unwrap();
        report(session, entry, BLOCKED).await.unwrap();
    }
    assert!(titles(&mut bench).await.is_empty());
    assert_eq!(
        left(&mut alice).await,
        ("deux".into(), PlaybackOutcome::Blocked)
    );
    bench.server.shutdown().await;
}

/// F520, F536: the requester alone, whoever else watches it; too late, the
/// others change nothing.
#[tokio::test]
async fn the_word_of_the_requester_is_enough() {
    let (mut bench, [mut alice, mut bob, mut carol], entry) = three_watch().await;
    let mut witness = bench.member("dave").await;
    report(&mut alice, entry, LIVE).await.unwrap();
    assert_eq!(titles(&mut bench).await, ["deux"]);
    assert_eq!(left(&mut bob).await, ("un".into(), PlaybackOutcome::Live));
    for session in [&mut bob, &mut carol] {
        assert_eq!(report(session, entry, LIVE).await, Ok(()));
    }
    assert_eq!(titles(&mut bench).await, ["deux"]);
    let told = bench.told(&mut witness).await;
    assert_eq!(told.iter().filter(|message| is_note(message)).count(), 1);
    bench.server.shutdown().await;
}

/// F536: an admin alone too, if they watch it; not from outside.
#[tokio::test]
async fn the_word_of_an_admin_who_watches_is_enough() {
    let (mut bench, [mut alice, _bob, _carol], entry) = three_watch().await;
    assert_eq!(report(&mut bench.root, entry, BLOCKED).await, INVALID);
    let salon = bench.channel("salon");
    join(&mut bench.root, salon).await.unwrap();
    assert_eq!(report(&mut bench.root, entry, BLOCKED).await, INVALID);
    assert_eq!(titles(&mut bench).await, ["un", "deux"]);
    watch(&mut bench.root, entry).await.unwrap();
    report(&mut bench.root, entry, BLOCKED).await.unwrap();
    assert_eq!(titles(&mut bench).await, ["deux"]);
    let note = next_note(&mut alice).await;
    assert_eq!(note.author_id, alice.user_id, "of the requester");
    bench.server.shutdown().await;
}

/// F536: a member who does not watch, or is elsewhere, passes nothing, even
/// if nobody watches it.
#[tokio::test]
async fn who_does_not_watch_says_nothing() {
    let mut bench = Bench::start().await;
    let (salon, jeu) = (bench.channel("salon"), bench.channel("jeu"));
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let mut carol = bench.seated("carol", jeu).await;
    let mut eve = bench.member("eve").await;
    bench.launch(&mut alice, "un").await.unwrap();
    let entry = bench.state(salon).await.id();
    for said in [BLOCKED, LIVE] {
        for session in [&mut alice, &mut bob, &mut carol, &mut eve] {
            assert_eq!(report(session, entry, said).await, INVALID);
        }
    }
    watch(&mut bob, entry).await.unwrap();
    unwatch(&mut bob, entry).await.unwrap();
    assert_eq!(report(&mut bob, entry, BLOCKED).await, INVALID);
    assert_eq!(titles(&mut bench).await, ["un"]);
    bench.server.shutdown().await;
}

/// F533, F536: the only one who can play it opens another view for a moment:
/// the video waits for them, whatever the others say; gone from the channel,
/// it passes.
#[tokio::test]
async fn a_hidden_player_does_not_lose_the_video() {
    let (mut bench, [mut alice, mut bob, mut carol], entry) = three_watch().await;
    let salon = bench.channel("salon");
    unwatch(&mut alice, entry).await.unwrap();
    plays(&mut carol, entry, 3600, 0).await.unwrap();
    report(&mut bob, entry, BLOCKED).await.unwrap();
    bench.advance(100).await;
    unwatch(&mut carol, entry).await.unwrap();
    report(&mut bob, entry, BLOCKED).await.unwrap();
    bench.advance(100).await;
    let shown = bench.state(salon).await;
    assert_eq!(
        (shown.id(), shown.at()),
        (entry, (PlaybackState::Waiting, 100))
    );
    watch(&mut carol, entry).await.unwrap();
    plays(&mut carol, entry, 3600, 100).await.unwrap();
    let shown = bench.state(salon).await;
    assert_eq!(shown.at(), (PlaybackState::Playing, 100));
    leave(&mut carol).await;
    assert_eq!(titles(&mut bench).await, ["deux"]);
    bench.server.shutdown().await;
}

/// F536: those who watched it leave the video, the channel, or the server:
/// the last ones who cannot play it make the queue go on.
#[tokio::test]
async fn a_departure_makes_the_queue_go_on() {
    let (mut bench, [mut alice, mut bob, mut carol], entry) = three_watch().await;
    let salon = bench.channel("salon");
    report(&mut bob, entry, BLOCKED).await.unwrap();
    unwatch(&mut alice, entry).await.unwrap();
    assert_eq!(titles(&mut bench).await, ["un", "deux"]);
    leave(&mut carol).await;
    let shown = bench.state(salon).await;
    assert_eq!(shown.titles(), ["deux"]);
    assert_eq!(left(&mut alice).await.1, PlaybackOutcome::Blocked);

    let entry = shown.id();
    for session in [&mut alice, &mut bob] {
        watch(session, entry).await.unwrap();
    }
    report(&mut bob, entry, LIVE).await.unwrap();
    assert_eq!(titles(&mut bench).await, ["deux"]);
    let gone = alice.user_id;
    drop(alice);
    let left_server = |message: &_| matches!(message, ServerMessage::UserDisconnected { user_id, .. } if *user_id == gone);
    bench.root.wait_for(left_server).await;
    assert!(titles(&mut bench).await.is_empty());
    assert_eq!(left(&mut bob).await, ("deux".into(), PlaybackOutcome::Live));
    bench.server.shutdown().await;
}
