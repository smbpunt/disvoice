//! The sound of the music, between a real server and a fake program (F544,
//! F547): what is asked, what is taken, and what is not. What the members hear
//! is in `music_voice`.

mod common;
mod files_common;
mod music_common;
mod play_common;
mod raw_common;
mod youtube_common;

use std::fmt::Write;
use std::time::{Duration, Instant};

use disvoice_protocol::companion::{CompanionFailure, FromCompanion, StreamId, ToCompanion};
use disvoice_protocol::{
    ChannelId, PlaybackAction, PlaybackHold, PlaybackMedia, PlaybackState, RetryDelay,
};
use files_common::Session;
use music_common::{KEY, Program, TOC, connected, key, launched, pass, raw_block, sound_frame};
use play_common::{Bench, CHANNELS, Shown, at, control, plays, watch};
use tokio_tungstenite::tungstenite::Message;

use PlaybackMedia::{Music, Video};
use PlaybackState::{Loading, Paused, Playing};

/// Longest wait for what the server does by itself.
const PATIENCE: Duration = Duration::from_secs(15);

/// Reads the music and the videos of this channel until `done`.
async fn until(bench: &mut Bench, channel: ChannelId, done: impl Fn(&Shown) -> bool) -> Shown {
    let reading = async {
        loop {
            let [music, _] = bench.both(channel).await;
            if done(&music) {
                return music;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let read = tokio::time::timeout(PATIENCE, reading).await;
    read.expect("the music in this state")
}

fn is(state: PlaybackState) -> impl Fn(&Shown) -> bool {
    move |music| music.current.is_some() && music.at().0 == state
}

const LOST: Option<PlaybackHold> = Some(PlaybackHold::Lost);

/// What holds the music back.
fn hold(music: &Shown) -> Option<PlaybackHold> {
    music.current.as_ref()?.hold
}

/// Alice, in "salon", launched these pieces; the first one is asked for.
async fn alice_launches(titles: &[&str]) -> (Bench, Program, Session, ChannelId) {
    let (bench, mut program) = connected().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    for title in titles {
        let queued = launched(&bench, &mut program, &mut alice, (Music, title)).await;
        queued.unwrap();
    }
    (bench, program, alice, salon)
}

/// The same, whose first piece is heard: ten seconds of it are sent.
async fn alice_hears(titles: &[&str]) -> (Bench, Program, Session, ChannelId, StreamId) {
    let (mut bench, mut program, alice, salon) = alice_launches(titles).await;
    let stream = program.prepare(0).await;
    for block in 0..10 {
        program.play(stream, 1, (block * 50, 50)).await;
    }
    until(&mut bench, salon, is(Playing)).await;
    (bench, program, alice, salon, stream)
}

/// F544: ten seconds are asked in advance, then one for each second heard; the
/// piece plays once the first second is there, and ends with its sound,
/// whatever its length was said to be. The next one is prepared before.
#[tokio::test]
async fn a_piece_plays_from_its_first_second_to_its_last_frame() {
    let (mut bench, mut program, _alice, salon) = alice_launches(&["un", "deux"]).await;
    let stream = program.prepare(0).await;
    program.alive().await;
    let [music, _] = bench.both(salon).await;
    assert_eq!(music.at(), (Loading, 0));
    program.play(stream, 1, (0, 50)).await;
    let music = until(&mut bench, salon, is(Playing)).await;
    assert_eq!(music.at(), (Playing, 0));
    for block in 1..10 {
        program.play(stream, 1, (block * 50, 50)).await;
    }
    bench.advance(1).await;
    assert_eq!(program.asked_read(stream).await, (500, 50));
    // Two frames more, and it is over: far from its ten minutes, and less than
    // thirty seconds from here.
    program.play(stream, 1, (500, 2)).await;
    program.end(stream, 502).await;
    bench.advance(1).await;
    let next = program.asked_open().await;
    assert_ne!(next, stream);
    for block in 0..10 {
        assert_eq!(program.asked_read(next).await, (block * 50, 50));
        program.play(next, 2, (block * 50, 50)).await;
    }
    let [music, _] = bench.both(salon).await;
    assert_eq!((music.at(), music.titles()[0]), ((Playing, 2), "un"));
    for _ in 0..9 {
        bench.advance(1).await;
        program.alive().await;
    }
    let music = until(&mut bench, salon, |music| music.titles() == ["deux"]).await;
    assert_eq!(music.at().1, 0, "it was ready");
    until(&mut bench, salon, is(Playing)).await;
    assert_eq!(program.next_sound().await, ToCompanion::Close { stream });
    bench.server.shutdown().await;
}

/// F547: a frame too large, one that does not last 20 ms, a block that nobody
/// asked for, or twice: the connection ends, and nothing of it is heard. The
/// program that comes back is asked for the same place.
#[tokio::test]
async fn sound_that_was_not_asked_for_ends_the_connection() {
    let (mut bench, mut program, _alice, salon) = alice_launches(&["un"]).await;
    let frame = sound_frame(1, 0);
    let (large, long) = (
        [&[TOC][..], &[0; 1000]].concat(),
        [&[0xFD][..], &[0; 8]].concat(),
    );
    type Wrong<'a> = Box<dyn Fn(StreamId) -> Message + 'a>;
    let wrong: [(&str, Wrong); 7] = [
        (
            "too large",
            Box::new(|stream| raw_block(stream, 0, &[&large])),
        ),
        ("40 ms", Box::new(|stream| raw_block(stream, 0, &[&long]))),
        ("empty", Box::new(|stream| raw_block(stream, 0, &[&[]]))),
        ("cut", Box::new(|_| Message::binary(vec![0; 5]))),
        (
            "elsewhere",
            Box::new(|stream| raw_block(stream, 7, &[&frame])),
        ),
        (
            "of another piece",
            Box::new(|stream| raw_block(StreamId(stream.0 + 1), 0, &[&frame])),
        ),
        (
            "too long a block",
            Box::new(|stream| raw_block(stream, 450, &[&frame[..]; 51])),
        ),
    ];
    for (what, message) in wrong {
        let stream = program.prepare(0).await;
        program.send_raw(message(stream)).await;
        let closed = tokio::time::timeout(PATIENCE, program.closed()).await;
        assert!(closed.is_ok(), "{what}");
        let music = until(&mut bench, salon, is(Paused)).await;
        assert_eq!((music.at().1, hold(&music)), (0, LOST), "{what}");
        program = Program::connect(bench.server.local_addr(), &key()).await;
    }
    // Asked for once, a block is taken once.
    let stream = program.prepare(0).await;
    program.play(stream, 1, (0, 50)).await;
    until(&mut bench, salon, is(Playing)).await;
    program.play(stream, 1, (0, 50)).await;
    program.closed().await;
    bench.server.shutdown().await;
}

/// T218: ten channels start together. Their hundred blocks are not counted in
/// the pace of the messages, which would hold them for six seconds and more.
#[tokio::test]
async fn ten_channels_opened_at_once_are_not_slowed_down() {
    let mut channels = format!("{CHANNELS}[playback]\ncompanion_key = \"{KEY}\"\n");
    for number in 0..10 {
        write!(
            channels,
            "[[channels]]\nname = \"voix{number}\"\ntype = \"voice\"\n"
        )
        .unwrap();
    }
    let mut bench = Bench::with_channels(&channels).await;
    let mut program = Program::connect(bench.server.local_addr(), &key()).await;
    let mut members = Vec::new();
    for number in 0..10 {
        let channel = bench.channel(&format!("voix{number}"));
        let mut member = bench.seated(&format!("membre{number}"), channel).await;
        let title = format!("titre {number}");
        let queued = launched(&bench, &mut program, &mut member, (Music, &title)).await;
        queued.unwrap();
        members.push((member, channel));
    }
    let mut streams = Vec::new();
    for _ in 0..10 {
        streams.push(program.prepare(0).await);
    }
    // Leaves the ordinary messages none of their pace.
    for _ in 0..60 {
        program.send_raw(Message::Pong(Vec::new().into())).await;
    }
    program.alive().await;
    let start = Instant::now();
    for block in 0..10 {
        for (stream, mark) in streams.iter().zip(1..) {
            program.play(*stream, mark, (block * 50, 50)).await;
        }
    }
    for (_, channel) in &members {
        until(&mut bench, *channel, is(Playing)).await;
    }
    // Answered once the last block is read.
    program.alive().await;
    let sent = start.elapsed();
    eprintln!("100 blocks of 10 channels taken in {sent:?}");
    assert!(sent < Duration::from_secs(3), "{sent:?}");
    bench.server.shutdown().await;
}

/// F544: after a skip, the next piece is asked for a second later: someone who
/// skips several of them asks YouTube for the last one only.
#[tokio::test]
async fn a_skipped_piece_is_not_asked_for() {
    let titles = ["un", "deux", "trois"];
    let (mut bench, mut program, mut alice, salon, stream) = alice_hears(&titles).await;
    for _ in 0..2 {
        let [music, _] = bench.both(salon).await;
        control(&mut alice, music.id(), PlaybackAction::Skip)
            .await
            .unwrap();
    }
    bench.settle().await;
    assert_eq!(program.sounds().await, [ToCompanion::Close { stream }]);
    bench.advance(1).await;
    match program.next_sound().await {
        // Third video of this YouTube, numbered from 0.
        ToCompanion::Open { video_id, .. } => assert!(video_id.as_str().ends_with('2')),
        other => panic!("open expected: {other:?}"),
    }
    let [music, _] = bench.both(salon).await;
    assert_eq!(music.titles(), ["trois"]);
    bench.server.shutdown().await;
}

/// F549: the program is lost, the ten seconds in advance play on, then the
/// music waits where it is; the program that comes back is asked for the rest
/// only.
#[tokio::test]
async fn the_music_goes_on_where_a_lost_program_left_it() {
    let (mut bench, program, _alice, salon, _) = alice_hears(&["un"]).await;
    drop(program);
    for _ in 0..9 {
        bench.advance(1).await;
        let music = until(&mut bench, salon, |_| true).await;
        assert_eq!(music.at().0, Playing);
        // The voice task looks at the time every 20 ms.
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    // Two seconds, one at a time: a longer one would be a voice task that slept.
    for _ in 0..2 {
        bench.advance(1).await;
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    let music = until(&mut bench, salon, is(Paused)).await;
    assert_eq!(hold(&music), LOST);
    let mut program = Program::connect(bench.server.local_addr(), &key()).await;
    let stream = program.asked_open().await;
    let (from, _) = program.asked_read(stream).await;
    assert_eq!(from, 500);
    program.play(stream, 1, (from, 50)).await;
    until(&mut bench, salon, is(Playing)).await;
    bench.server.shutdown().await;
}

/// F521 and F544: the music and a video play together, and neither stops with
/// the other; a piece whose address is refused waits without losing the queue.
#[tokio::test]
async fn a_music_and_a_video_play_together() {
    let (mut bench, mut program, mut alice, salon, _) = alice_hears(&["un", "deux"]).await;
    let queued = launched(&bench, &mut program, &mut alice, (Video, "une vidéo")).await;
    assert_eq!(queued, Ok((0, 1, 1)));
    let [_, video] = bench.both(salon).await;
    watch(&mut alice, video.id()).await.unwrap();
    plays(&mut alice, video.id(), 600, 0).await.unwrap();
    bench.advance(1).await;
    let [music, video] = bench.both(salon).await;
    assert_eq!((music.at().0, video.at()), (Playing, (Playing, 1)));
    control(&mut alice, music.id(), PlaybackAction::Skip)
        .await
        .unwrap();
    bench.advance(1).await;
    let stream = loop {
        if let ToCompanion::Open { stream, .. } = program.next_sound().await {
            break stream;
        }
    };
    let retry_in_ms = RetryDelay::new(300_000).unwrap();
    let reason = CompanionFailure::AddressRefused { retry_in_ms };
    let failed = FromCompanion::StreamFailed { stream, reason };
    program.send(&failed).await;
    let music = until(&mut bench, salon, is(Paused)).await;
    assert_eq!(music.titles(), ["deux"]);
    assert_eq!(hold(&music), Some(PlaybackHold::Refused { retry_in_ms }));
    let [_, video] = bench.both(salon).await;
    assert_eq!(video.at(), (Playing, 2));
    // Once the wait is over, « Reprendre » asks for it again.
    pass(&mut bench, &mut program, 300).await;
    let music = until(&mut bench, salon, |music| {
        hold(music) == Some(PlaybackHold::Ready)
    })
    .await;
    let [_, video] = bench.both(salon).await;
    assert_eq!(video.at(), (Playing, 302));
    let position_ms = at(0);
    let resume = PlaybackAction::Resume { position_ms };
    control(&mut alice, music.id(), resume).await.unwrap();
    let again = loop {
        if let ToCompanion::Open { stream, .. } = program.next_sound().await {
            break stream;
        }
    };
    program.play(again, 2, (0, 50)).await;
    until(&mut bench, salon, is(Playing)).await;
    bench.server.shutdown().await;
}
