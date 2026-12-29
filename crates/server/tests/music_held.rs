//! Music held back, between a real server and a fake program that leaves,
//! comes back, and whose address YouTube refuses (F544, F549, F564): what each
//! person is told, and what is asked of the program. Each passage has its own
//! test next to the queue, and what is heard of ten pieces in `chain`.

mod common;
mod files_common;
mod music_common;
mod play_common;
mod raw_common;
mod youtube_common;

use std::time::Duration;

use disvoice_protocol::companion::{
    CompanionFailure, CompanionFault, CompanionHealth, FromCompanion, StreamId, ToCompanion,
};
use disvoice_protocol::{
    ChannelId, ClientMessage, PlaybackAction, PlaybackCount, PlaybackEvent, PlaybackFailure,
    PlaybackHold, PlaybackMedia, PlaybackRequest, PlaybackState, PlaybackStopReason, RetryDelay,
    ServerMessage,
};
use files_common::Session;
use music_common::{
    Program, accepted, connected, key, launched, music, pass, playlist, queued, ready, results,
    search, start, version,
};
use play_common::{Bench, Shown, control, playback_events};

use PlaybackMedia::Music;
use PlaybackState::{Loading, Paused, Playing};

/// Longest wait for what the server does by itself.
const PATIENCE: Duration = Duration::from_secs(15);

const LOST: Option<PlaybackHold> = Some(PlaybackHold::Lost);
const READY: Option<PlaybackHold> = Some(PlaybackHold::Ready);

fn refused(seconds: u64) -> Option<PlaybackHold> {
    let retry_in_ms = RetryDelay::new(seconds * 1000).unwrap();
    Some(PlaybackHold::Refused { retry_in_ms })
}

/// State of the music, and what holds it back.
fn held(shown: &Shown) -> (PlaybackState, Option<PlaybackHold>) {
    (shown.at().0, shown.current.as_ref().unwrap().hold)
}

/// Reads the music of this channel until it is so.
async fn until(
    bench: &mut Bench,
    channel: ChannelId,
    expected: (PlaybackState, Option<PlaybackHold>),
) -> Shown {
    let mut last = None;
    let reading = async {
        loop {
            let [music, _] = bench.both(channel).await;
            if held(&music) == expected {
                return music;
            }
            last = Some(music);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let read = tokio::time::timeout(PATIENCE, reading).await;
    read.unwrap_or_else(|_| panic!("{expected:?} expected: {last:?}"))
}

/// Alice, in "salon", launched "un" and "deux"; ten seconds of "un" are sent,
/// and it plays.
async fn alice_hears() -> (Bench, Program, Session, ChannelId) {
    let (mut bench, mut program) = connected().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    for title in ["un", "deux"] {
        let queued = launched(&bench, &mut program, &mut alice, (Music, title)).await;
        queued.unwrap();
    }
    let stream = program.prepare(0).await;
    play_ten_seconds(&mut program, stream, 0).await;
    until(&mut bench, salon, (Playing, None)).await;
    (bench, program, alice, salon)
}

async fn play_ten_seconds(program: &mut Program, stream: StreamId, from: u32) {
    for block in 0..10 {
        program.play(stream, 1, (from + block * 50, 50)).await;
    }
}

/// The program leaves, and what was in advance is played: the music is lost.
async fn lose(bench: &mut Bench, program: Program, salon: ChannelId) {
    drop(program);
    for _ in 0..9 {
        bench.advance(1).await;
        let [music, _] = bench.both(salon).await;
        assert_eq!(held(&music), (Playing, None), "the advance plays");
        // The voice task looks at the time every 20 ms.
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    for _ in 0..2 {
        bench.advance(1).await;
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    let music = until(bench, salon, (Paused, LOST)).await;
    assert_eq!(music.titles(), ["un", "deux"]);
}

async fn resume(alice: &mut Session, music: &Shown) {
    let position_ms = music.current.as_ref().unwrap().clock.position_ms;
    let resume = PlaybackAction::Resume { position_ms };
    control(alice, music.id(), resume).await.unwrap();
}

/// Reads `open` of the next piece, whatever comes before it.
async fn next_open(program: &mut Program) -> StreamId {
    loop {
        if let ToCompanion::Open { stream, .. } = program.next_sound().await {
            return stream;
        }
    }
}

/// Music, playlists and searches of Alice are answered at once: YouTube
/// refuses, for this many seconds.
async fn launches_are_refused(bench: &Bench, alice: &mut Session, seconds: u64) {
    let general = bench.channel("général");
    let retry_in_ms = RetryDelay::new(seconds * 1000).unwrap();
    let refuses = PlaybackFailure::YoutubeRefuses { retry_in_ms };
    // More than a member may launch in a minute.
    for _ in 0..6 {
        for request in [
            music(general, "aaaaaaaaaaa"),
            start(general, Music, playlist()),
        ] {
            let id = accepted(alice, request).await;
            assert_eq!(queued(alice, id).await, Err(refuses));
        }
        let id = accepted(alice, search("une chanson")).await;
        assert_eq!(results(alice, id).await, Err(refuses));
    }
}

/// F564: YouTube refuses the address: the piece keeps its place, and is told
/// so with the wait. Meanwhile, `!play`, a playlist and a search are answered
/// at once, without asking the program nor counting for the rate, and nothing
/// goes on. Once it is over, the music waits for someone, who has it asked for
/// again.
#[tokio::test]
async fn a_refusal_holds_the_music_until_someone_resumes_it() {
    let (mut bench, mut program, mut alice, salon) = alice_hears().await;
    let [un, _] = bench.both(salon).await;
    control(&mut alice, un.id(), PlaybackAction::Skip)
        .await
        .unwrap();
    bench.advance(1).await;
    let stream = next_open(&mut program).await;
    let retry_in_ms = RetryDelay::new(600_000).unwrap();
    let reason = CompanionFailure::AddressRefused { retry_in_ms };
    program
        .send(&FromCompanion::StreamFailed { stream, reason })
        .await;
    let deux = until(&mut bench, salon, (Paused, refused(600))).await;
    assert_eq!(deux.titles(), ["deux"]);
    let told = bench.told(&mut alice).await;
    let last = playback_events(&told)
        .into_iter()
        .rfind(|event| matches!(event, PlaybackEvent::PlaybackChanged { .. }));
    let Some(PlaybackEvent::PlaybackChanged { current, .. }) = last else {
        panic!("{told:?}")
    };
    assert_eq!(current.as_ref().unwrap().hold, refused(600));

    pass(&mut bench, &mut program, 100).await;
    launches_are_refused(&bench, &mut alice, 500).await;
    resume(&mut alice, &deux).await;
    assert_eq!(program.sounds().await.len(), 10, "the reads of before");
    assert!(program.idle().await);
    let [music, _] = bench.both(salon).await;
    assert_eq!(held(&music), (Paused, refused(500)));

    pass(&mut bench, &mut program, 499).await;
    let [music, _] = bench.both(salon).await;
    assert_eq!(held(&music), (Paused, refused(1)));
    bench.advance(1).await;
    until(&mut bench, salon, (Paused, READY)).await;
    assert_eq!(program.sounds().await, []);
    resume(&mut alice, &music).await;
    let stream = program.prepare(0).await;
    play_ten_seconds(&mut program, stream, 0).await;
    until(&mut bench, salon, (Playing, None)).await;
    let queued = launched(&bench, &mut program, &mut alice, (Music, "trois")).await;
    assert_eq!(queued, Ok((1, 1, 1)), "launched again");
    bench.server.shutdown().await;
}

/// F549: back within the minute, the program is asked for the rest, and the
/// music goes on by itself, where it was.
#[tokio::test]
async fn the_music_goes_on_by_itself_after_a_short_loss() {
    let (mut bench, program, _alice, salon) = alice_hears().await;
    lose(&mut bench, program, salon).await;
    bench.advance(20).await;
    let mut program = Program::connect(bench.server.local_addr(), &key()).await;
    let stream = program.prepare(500).await;
    until(&mut bench, salon, (Loading, None)).await;
    program.play(stream, 1, (500, 50)).await;
    let music = until(&mut bench, salon, (Playing, None)).await;
    assert_eq!(music.at().1, 10);
    bench.server.shutdown().await;
}

/// F549: after more than a minute, it waits for someone; a program that comes
/// back still refused is told so first.
#[tokio::test]
async fn the_music_waits_for_someone_after_a_long_loss() {
    let (mut bench, program, mut alice, salon) = alice_hears().await;
    lose(&mut bench, program, salon).await;
    bench.advance(80).await;
    let mut program = Program::connect(bench.server.local_addr(), &key()).await;
    let music = until(&mut bench, salon, (Paused, READY)).await;
    assert_eq!((music.at().1, music.titles()), (10, vec!["un", "deux"]));
    let retry_in_ms = RetryDelay::new(60_000).unwrap();
    let reason = CompanionFault::YoutubeRefuses { retry_in_ms };
    let refuses = CompanionHealth::Degraded {
        yt_dlp: Some(version("2026.12.22")),
        reason,
    };
    program.send(&FromCompanion::Status(refuses)).await;
    until(&mut bench, salon, (Paused, refused(60))).await;
    program.send(&FromCompanion::Status(ready())).await;
    until(&mut bench, salon, (Paused, READY)).await;
    assert_eq!(program.sounds().await, []);
    resume(&mut alice, &music).await;
    let stream = program.prepare(500).await;
    program.play(stream, 1, (500, 50)).await;
    until(&mut bench, salon, (Playing, None)).await;
    bench.server.shutdown().await;
}

/// F549: after ten minutes, the whole queue goes at once. Those inside are told
/// why, once; whoever is outside only learns that nothing plays any more.
#[tokio::test]
async fn ten_minutes_without_a_program_stop_the_music() {
    let (mut bench, program, mut alice, salon) = alice_hears().await;
    let mut bob = bench.seated("bob", salon).await;
    let mut carol = bench.member("carol").await;
    lose(&mut bench, program, salon).await;
    // Eleven seconds after the loss.
    bench.advance(588).await;
    let [music, _] = bench.both(salon).await;
    assert_eq!(held(&music), (Paused, LOST));
    for session in [&mut alice, &mut bob, &mut carol] {
        let told = bench.told(session).await;
        let stopped =
            |event: &&PlaybackEvent| matches!(event, PlaybackEvent::PlaybackStopped { .. });
        assert!(!playback_events(&told).iter().any(stopped));
    }
    bench.advance(1).await;
    let over = PlaybackEvent::PlaybackChanged {
        channel_id: salon,
        media: Music,
        current: None,
    };
    let stopped = PlaybackEvent::PlaybackStopped {
        channel_id: salon,
        reason: PlaybackStopReason::MusicLost,
        removed: PlaybackCount::new(2).unwrap(),
    };
    // Before anything else is read by the admin, who is outside.
    let fetch = PlaybackRequest::FetchPlayback { channel_id: salon };
    let seen = bench.root.ask(ClientMessage::Playback(fetch)).await.1;
    let mut seen = playback_events(&seen);
    seen.retain(|event| !matches!(event, PlaybackEvent::PlaybackQueueChanged { .. }));
    assert!(
        seen.iter().all(|event| **event == over) && !seen.is_empty(),
        "{seen:?}"
    );
    for session in [&mut alice, &mut bob] {
        let told = bench.told(session).await;
        let mut told = playback_events(&told);
        told.retain(|event| !matches!(event, PlaybackEvent::PlaybackQueueChanged { .. }));
        assert_eq!(told, [&over, &stopped]);
    }
    let told: Vec<ServerMessage> = bench.told(&mut carol).await;
    assert_eq!(playback_events(&told), [&over]);
    bench.advance(600).await;
    let told = bench.told(&mut alice).await;
    assert_eq!(playback_events(&told), Vec::<&PlaybackEvent>::new());
    bench.server.shutdown().await;
}
