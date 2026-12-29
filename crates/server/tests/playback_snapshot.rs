//! The state of the server while a great many channels play (F543): it stays
//! within a frame, and nothing is missing once the messages that follow are
//! read.

mod common;
mod files_common;
mod music_common;
mod play_common;
mod raw_common;
mod youtube_common;

use std::collections::{BTreeMap, BTreeSet};

use common::Client;
use disvoice_protocol::{
    ClientMessage, CurrentPlayback, MAX_FRAME_BYTES, MAX_NICKNAME_CHARS, MAX_PREVIEW_TITLE_CHARS,
    PlaybackEvent, PlaybackMedia, Role, ServerMessage, Status,
};
use files_common::Session;
use music_common::{Program, declared, key, launched};
use play_common::{Bench, CHANNELS, join, playback_events};

/// Channels that play at once: with the longest titles and nicknames, more
/// than what a frame holds.
const PLAYING: usize = 80;

/// What `welcome` may spend on what plays; the rest of it (channels, members)
/// needs the remainder.
const SHARE: usize = MAX_FRAME_BYTES / 4;

#[tokio::test]
async fn a_great_many_playbacks_do_not_overflow_the_welcome() {
    let mut channels = CHANNELS.to_owned();
    for n in 0..PLAYING {
        channels += &format!("[[channels]]\nname = \"v{n}\"\ntype = \"voice\"\n");
    }
    let mut bench = Bench::with_channels(&channels).await;
    // The longest characters in JSON that these types accept.
    let title = "😀".repeat(MAX_PREVIEW_TITLE_CHARS);
    let mut alice = bench.member(&"😀".repeat(MAX_NICKNAME_CHARS)).await;
    // She launches and goes on: the time does not move, an empty channel
    // keeps what it plays.
    let mut expected = BTreeSet::new();
    for n in 0..PLAYING {
        let channel = bench.channel(&format!("v{n}"));
        join(&mut alice, channel).await.unwrap();
        assert_eq!(bench.launch(&mut alice, &title).await, Ok(0));
        expected.insert(channel);
    }

    let address = bench.server.local_addr();
    let (mut bob, frame) =
        Session::open_framed(address, &Client::new(), "bob", Status::Online).await;
    let snapshot = &bob.server.playbacks;
    let bytes = serde_json::to_string(snapshot).unwrap().len();
    let one = bytes / snapshot.len();
    assert!(
        one * PLAYING > MAX_FRAME_BYTES,
        "{one} bytes each: all would fit"
    );
    assert!(bytes <= SHARE, "{bytes} bytes for {}", snapshot.len());
    assert!(frame.len() <= MAX_FRAME_BYTES, "{} bytes", frame.len());
    println!("{one} bytes each, {bytes} for all, {} in all", frame.len());

    let mut seen: BTreeSet<_> = snapshot.iter().map(|one| one.channel_id).collect();
    assert!(seen.len() < PLAYING);
    for event in playback_events(&bench.told(&mut bob).await) {
        let PlaybackEvent::PlaybackChanged {
            channel_id,
            media: PlaybackMedia::Video,
            current: Some(_),
        } = event
        else {
            panic!("only what plays: {event:?}")
        };
        seen.insert(*channel_id);
    }
    assert_eq!(seen, expected);
    bench.server.shutdown().await;
}

/// F521, F543: more than what a `welcome` holds, music and videos together,
/// even if it stops between the two of a channel: nothing is missing, nor told
/// of the wrong kind.
#[tokio::test]
async fn a_welcome_too_short_for_both_is_completed() {
    let mut channels = declared();
    for n in 0..9 {
        channels += &format!("[[channels]]\nname = \"v{n}\"\ntype = \"voice\"\n");
    }
    let mut bench = Bench::with_channels(&channels).await;
    let mut program = Program::connect(bench.server.local_addr(), &key()).await;
    let mut alice = bench.member("alice").await;
    let mut expected = BTreeMap::new();
    for n in 0..9 {
        let channel = bench.channel(&format!("v{n}"));
        join(&mut alice, channel).await.unwrap();
        for media in PlaybackMedia::ALL {
            // The first channel only has a video: the 16th is a music, whose
            // channel also has a video.
            if (n, media) != (0, PlaybackMedia::Music) {
                let title = format!("{media:?} {n}");
                let launch = (media, title.as_str());
                let queued = launched(&bench, &mut program, &mut alice, launch).await;
                assert_eq!(queued, Ok((0, 1, 1)));
                expected.insert((channel, media), title);
            }
        }
    }

    let mut bob = bench.member("bob").await;
    let held = bob.server.playbacks.iter();
    let title = |current: &CurrentPlayback| current.entry.title.as_str().to_owned();
    let mut seen: BTreeMap<_, _> = held
        .map(|one| ((one.channel_id, one.media), title(&one.current)))
        .collect();
    assert_eq!((expected.len(), seen.len()), (17, 16));
    let last = bob.server.playbacks.last().unwrap();
    assert_eq!(last.media, PlaybackMedia::Music, "cut within a channel");
    for event in playback_events(&bench.told(&mut bob).await) {
        let PlaybackEvent::PlaybackChanged {
            channel_id,
            media,
            current: Some(current),
        } = event
        else {
            panic!("only what plays: {event:?}")
        };
        seen.insert((*channel_id, *media), title(current));
    }
    assert_eq!(seen, expected);
    bench.server.shutdown().await;
}

/// F533, F543: too many play for a refreshed state to hold them all: it holds
/// those of the voice channel of its reader first, whose player would close
/// without its video, even told right after.
#[tokio::test]
async fn a_refreshed_state_holds_ones_own_channel_first() {
    let mut channels = declared();
    for n in 0..9 {
        channels += &format!("[[channels]]\nname = \"v{n}\"\ntype = \"voice\"\n");
    }
    let mut bench = Bench::with_channels(&channels).await;
    let mut program = Program::connect(bench.server.local_addr(), &key()).await;
    let mut alice = bench.member("alice").await;
    // She stays in the last one, the ninth.
    for n in 0..9 {
        let channel = bench.channel(&format!("v{n}"));
        join(&mut alice, channel).await.unwrap();
        for media in PlaybackMedia::ALL {
            let launch = (media, "Un titre");
            let queued = launched(&bench, &mut program, &mut alice, launch).await;
            assert_eq!(queued, Ok((0, 1, 1)));
        }
    }
    let promotion = ClientMessage::SetRole {
        user_id: alice.user_id,
        role: Role::Admin,
    };
    bench.root.ask(promotion).await.0.unwrap();
    let refreshed = |message: &_| matches!(message, ServerMessage::ViewRefreshed { .. });
    let ServerMessage::ViewRefreshed { server } = alice.wait_for(refreshed).await else {
        unreachable!()
    };
    let held = server
        .playbacks
        .iter()
        .map(|one| (one.channel_id, one.media));
    let held: Vec<_> = held.collect();
    assert_eq!(held.len(), 16);
    let hers = PlaybackMedia::ALL.map(|media| (bench.channel("v8"), media));
    assert_eq!(held[..2], hers);
    bench.server.shutdown().await;
}
