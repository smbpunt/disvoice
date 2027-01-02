//! What the server logs of the music program (F330, F547): neither a search,
//! nor a video, nor a title, nor an address, nor what the program sends out of
//! place. The logs of this binary are captured whole; the lines of the crates
//! of the server are checked.

mod common;
mod files_common;
mod music_common;
mod play_common;
mod raw_common;
mod youtube_common;

use std::io::Write;
use std::sync::{Arc, Mutex, PoisonError};

use disvoice_protocol::companion::{CompanionAuth, CompanionFailure};
use disvoice_protocol::{OLDEST_PROTOCOL_VERSION, PlaybackMedia};
use music_common::{
    Program, accepted, connected, failed, found, key, music, other_key, playlist, queued, results,
    search, start,
};
use tokio_tungstenite::tungstenite::Message;

const SEARCHED: &str = "recherche-intime-42";
const TITLE: &str = "titre-intime-42";
const VIDEO: &str = "intimevid42";
const OUT_OF_PLACE: &str = "https://signee-42.googlevideo.com/videoplayback";
const ADDRESS: &str = "127.0.0.1";

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let mut bytes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        bytes.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn the_logs_say_nothing_of_what_is_played() {
    let capture = Capture::default();
    let writer = capture.clone();
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .init();
    let (bench, mut program) = connected().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;

    let id = accepted(&mut alice, search(SEARCHED)).await;
    program.find(vec![found(VIDEO, TITLE, 60)]).await;
    results(&mut alice, id).await.unwrap();
    let id = accepted(&mut alice, search(SEARCHED)).await;
    let (number, _) = program.asked_search().await;
    let nothing = failed(number, CompanionFailure::YoutubeUnavailable);
    program.send(&nothing).await;
    results(&mut alice, id).await.unwrap_err();
    let id = accepted(&mut alice, music(text, VIDEO)).await;
    program.describe(TITLE, 60).await;
    queued(&mut alice, id).await.unwrap();
    let id = accepted(&mut alice, start(text, PlaybackMedia::Music, playlist())).await;
    program.next().await;
    let unreadable = format!(r#"{{"type":"listed","url":"{OUT_OF_PLACE}"}}"#);
    program.send_raw(Message::text(unreadable)).await;
    program.closed().await;
    queued(&mut alice, id).await.unwrap_err();
    let server = bench.server.local_addr();
    Program::refused(server, |program| program.proof(&other_key())).await;
    for _ in 0..3 {
        let outdated = |program: &Program| CompanionAuth {
            protocol_version: OLDEST_PROTOCOL_VERSION - 1,
            ..program.proof(&key())
        };
        Program::refused(server, outdated).await;
    }
    drop(Program::connect(server, &key()).await);
    bench.server.shutdown().await;

    let bytes = capture.0.lock().unwrap_or_else(PoisonError::into_inner);
    let logs = String::from_utf8_lossy(&bytes).into_owned();
    let of_server = |line: &&str| {
        let target = line.split_whitespace().nth(2).unwrap_or_default();
        // The client of the tests knows its own address.
        target.starts_with("disvoice_server")
    };
    let ours: Vec<&str> = logs.lines().filter(of_server).collect();
    assert!(
        ours.iter()
            .any(|line| line.contains("music program connected"))
    );
    // F623: which side to update, once.
    let warned = |line: &&&str| line.contains(" WARN ") && line.contains("update the program");
    assert_eq!(ours.iter().filter(warned).count(), 1);
    for secret in [SEARCHED, TITLE, VIDEO, OUT_OF_PLACE, "PLune-liste"] {
        let found: Vec<_> = ours.iter().filter(|line| line.contains(secret)).collect();
        assert!(found.is_empty(), "{secret} in the logs: {found:?}");
    }
    let of_music = ours
        .iter()
        .filter(|line| line.contains("disvoice_server::music"));
    let of_music: Vec<_> = of_music.collect();
    assert!(!of_music.is_empty());
    let named = of_music.iter().find(|line| line.contains(ADDRESS));
    assert_eq!(named, None);
}
