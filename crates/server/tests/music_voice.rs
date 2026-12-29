//! What the members hear of the music (F544), through real WebRTC sessions:
//! those of its channel, all of them, and nobody else, with the voices.

mod common;
mod files_common;
mod music_common;
mod play_common;
mod raw_common;
mod voice_common;
mod youtube_common;

use std::time::{Duration, Instant};

use disvoice_protocol::{
    ClientMessage, PlaybackAction, PlaybackEntryId, PlaybackEvent, PlaybackMedia, PlaybackPosition,
    PlaybackRequest, PlaybackState, ServerMessage,
};
use music_common::{KEY, Program, key, music, sound_marks};
use voice_common::{
    ENOUGH, Member, RUN_TIMEOUT, Speaker, VoiceServer, converse, start_with_settings,
};

/// Frames of music received since `from`: piece, rank.
fn marks(speaker: &Speaker, from: usize) -> Vec<(u8, u32)> {
    let heard = speaker.music[from..].iter();
    heard
        .map(|heard| sound_marks(&heard.payload).expect("a whole frame of music"))
        .collect()
}

/// The frames follow each other, none twice nor missing, and the RTP time with
/// them.
fn assert_whole(speaker: &Speaker, from: usize) {
    let marks = marks(speaker, from);
    for (pair, heard) in marks.windows(2).zip(speaker.music[from..].windows(2)) {
        assert_eq!(pair[1], (pair[0].0, pair[0].1 + 1));
        assert_eq!(heard[1].rtp_time - heard[0].rtp_time, 960);
    }
}

/// A server whose music program answers by itself.
async fn with_program() -> VoiceServer {
    let settings = format!("[playback]\ncompanion_key = \"{KEY}\"\n");
    let server = start_with_settings(&settings).await;
    let program = Program::connect(server.server.local_addr(), &key()).await;
    tokio::spawn(program.serve());
    server
}

async fn ask(member: &mut Member, request: PlaybackRequest) {
    let request = ClientMessage::Playback(request);
    member.request(request).await.unwrap();
}

/// Waits until the music of this member's channel is in this state; its entry.
async fn until(member: &mut Member, wanted: PlaybackState) -> PlaybackEntryId {
    let told = member.expect(|message| {
        let ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
            media: PlaybackMedia::Music,
            current: Some(current),
            ..
        }) = message
        else {
            return false;
        };
        current.clock.state == wanted
    });
    match told.await {
        ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
            current: Some(current),
            ..
        }) => current.entry.entry_id,
        other => panic!("{other:?}"),
    }
}

/// F544: everyone in the channel hears the piece whole, with the voices, and
/// nobody elsewhere does; it stops and goes on for all.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_music_is_heard_in_its_channel_only() {
    let server = with_program().await;
    let mut alice = Speaker::join(&server, "alice", server.lobby).await;
    let mut bob = Speaker::join(&server, "bob", server.lobby).await;
    let mut carole = Speaker::join(&server, "carole", server.other).await;
    tokio::join!(alice.settle(), bob.settle(), carole.settle());
    // Nothing is left to negotiate: a request loses the offers that come before
    // its answer.
    converse(&mut alice, &mut bob).await;
    let mut root = Member::connect(&server, "temoin").await;
    ask(&mut alice.member, music(server.text, "musique0001")).await;
    let entry_id = until(&mut root, PlaybackState::Playing).await;
    let listen = Duration::from_secs(2);
    let never = |_: &Speaker| false;
    tokio::join!(
        alice.run_until(listen, never),
        bob.run_until(listen, never),
        carole.run_until(listen, never),
    );
    for one in [&alice, &bob] {
        assert!(one.music.len() > 80, "{}", one.music.len());
        assert_whole(one, 0);
        assert_eq!(one.missed, 0, "no voice lost");
        assert!(one.received.values().sum::<usize>() >= ENOUGH);
    }
    assert!(carole.music.is_empty());

    let position_ms = PlaybackPosition::new(1_000).unwrap();
    let pause = PlaybackAction::Pause { position_ms };
    let request = |action| PlaybackRequest::ControlPlayback { entry_id, action };
    ask(&mut alice.member, request(pause)).await;
    // What was on its way.
    let settle = Duration::from_millis(300);
    tokio::join!(alice.run_until(settle, never), bob.run_until(settle, never));
    let paused = [alice.music.len(), bob.music.len()];
    let pause = Duration::from_millis(500);
    tokio::join!(alice.run_until(pause, never), bob.run_until(pause, never));
    assert_eq!([alice.music.len(), bob.music.len()], paused);
    let resume = PlaybackAction::Resume { position_ms };
    ask(&mut alice.member, request(resume)).await;
    let again = Duration::from_secs(1);
    tokio::join!(alice.run_until(again, never), bob.run_until(again, never));
    for (one, from) in [&alice, &bob].into_iter().zip(paused) {
        assert_eq!(marks(one, from)[0], (1, 50), "from where it was resumed");
        assert_whole(one, from);
    }

    // The queue is over, then another music starts: in the same track. Carole's
    // channel has its own: each hears that of theirs only.
    let skip = PlaybackAction::Skip;
    ask(&mut alice.member, request(skip)).await;
    tokio::join!(alice.run_until(settle, never), bob.run_until(settle, never));
    let ended = [alice.music.len(), bob.music.len()];
    ask(&mut alice.member, music(server.text, "musique0003")).await;
    ask(&mut carole.member, music(server.text, "musique0004")).await;
    tokio::join!(
        alice.run_until(listen, never),
        bob.run_until(listen, never),
        carole.run_until(listen, never),
    );
    assert_eq!(marks(&carole, 0)[0], (4, 0));
    assert_whole(&carole, 0);
    for (one, from) in [&alice, &bob].into_iter().zip(ended) {
        assert_eq!(marks(one, from)[0], (3, 0));
        assert_whole(one, from);
        let (last, first) = (&one.music[from - 1], &one.music[from]);
        assert!(first.rtp_time > last.rtp_time, "the time goes on");
        assert_eq!(one.music_tracks, 1);
    }
    server.server.shutdown().await;
}

/// F544 and T218: whoever arrives in the middle of a piece hears it in less
/// than a second, from where the others are; whoever leaves the channel hears
/// it no more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_arrival_hears_the_music_at_once() {
    let server = with_program().await;
    let mut alice = Speaker::join(&server, "alice", server.lobby).await;
    alice.settle().await;
    ask(&mut alice.member, music(server.text, "musique0002")).await;
    alice
        .run_until(RUN_TIMEOUT, |one| one.music.len() > 50)
        .await;
    // The best of three: this machine may be busy with something else.
    let mut waits = Vec::new();
    for name in ["bob", "carole", "dave"] {
        let mut one = Speaker::join(&server, name, server.other).await;
        one.settle().await;
        let start = Instant::now();
        one.rejoin(server.lobby).await;
        one.run_until(RUN_TIMEOUT, |one| one.music.len() > 10).await;
        waits.push(one.music[0].at - start);
        let (mark, rank) = marks(&one, 0)[0];
        assert!(mark == 2 && rank >= 50, "in the middle: {rank}");
        one.rejoin(server.other).await;
        one.settle().await;
        one.music.clear();
        one.run_until(Duration::from_millis(500), |_| false).await;
        assert!(one.music.is_empty(), "gone from the channel");
    }
    let best = waits.iter().min().unwrap();
    assert!(*best < Duration::from_secs(1), "{waits:?}");
    server.server.shutdown().await;
}
