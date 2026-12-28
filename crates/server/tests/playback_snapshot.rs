//! `welcome` while a great many channels play (F543): it stays within a
//! frame, and nothing is missing once the messages that follow are read.

mod common;
mod files_common;
mod play_common;
mod raw_common;
mod youtube_common;

use std::collections::BTreeSet;

use common::Client;
use disvoice_protocol::{
    MAX_FRAME_BYTES, MAX_NICKNAME_CHARS, MAX_PREVIEW_TITLE_CHARS, PlaybackEvent, PlaybackMedia,
    Status,
};
use files_common::Session;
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
            media,
            current,
        } = event
        else {
            panic!("only what plays: {event:?}")
        };
        // Told of both kinds: nothing is played as music.
        assert_eq!(current.is_some(), *media == PlaybackMedia::Video);
        seen.insert(*channel_id);
    }
    assert_eq!(seen, expected);
    bench.server.shutdown().await;
}
