//! The real music program against the real server (F545 to F547): its
//! connection, its proof, its requests and its return. Only what it asks
//! `yt-dlp` is replaced: no test reaches YouTube.
#![cfg(unix)]

mod common;
mod files_common;
mod music_common;
mod play_common;
mod playback_common;
mod raw_common;
mod youtube_common;

use std::sync::Arc;
use std::time::Duration;

use common::Client;
use disvoice_music::link::{Delays, Link};
use disvoice_music::sounds::{SoundLimits, Sounds};
use disvoice_music::{CompanionKey, Description, Extractor, Listing, SoundPart};
use disvoice_protocol::companion::{CompanionFailure, CompanionHealth, FoundVideos};
use disvoice_protocol::{
    CompanionState, FeatureState, PlaybackCount, PlaybackFailure, PlaybackMedia, PlaybackSearch,
    PlaylistId, VideoId,
};
use disvoice_server::{ManualClock, start as start_server};
use files_common::Session;
use music_common::{
    accepted, found, lasts, music, playlist, queued, ready, results, search, start, text, videos,
};
use play_common::{CHANNELS, join};
use playback_common::{ON, status_of};
use tokio::sync::{mpsc, watch};

/// Video that does not exist.
const UNKNOWN: &str = "unknownunkn";

/// Answers without `yt-dlp`.
struct FakeExtractor(watch::Sender<CompanionHealth>);

impl Extractor for FakeExtractor {
    async fn describe(&self, video: &VideoId) -> Result<Description, CompanionFailure> {
        if video.as_str() == UNKNOWN {
            return Err(CompanionFailure::NotFound);
        }
        Ok(Description {
            title: text("Une chanson"),
            duration_ms: lasts(60),
        })
    }

    async fn search(&self, searched: &PlaybackSearch) -> Result<FoundVideos, CompanionFailure> {
        let one = found("aaaaaaaaaaa", searched.as_str(), 60);
        Ok(FoundVideos::new(vec![one]).unwrap())
    }

    async fn list(
        &self,
        _: &PlaylistId,
        limit: PlaybackCount,
    ) -> Result<Listing, CompanionFailure> {
        Ok(Listing {
            title: Some(text("Une playlist")),
            videos: videos(&vec![Some(60); limit.get() as usize]),
            total: 480,
        })
    }

    /// The server does not ask for any sound yet (T222).
    async fn sound(&self, _: &VideoId, _: mpsc::Sender<SoundPart>) -> Result<(), CompanionFailure> {
        Err(CompanionFailure::Internal)
    }

    fn health(&self) -> watch::Receiver<CompanionHealth> {
        self.0.subscribe()
    }
}

/// Waits until the admin is told this state of the program.
async fn until(root: &mut Session, state: &CompanionState) {
    let expected = (ON, state.clone());
    root.wait_for(|m| status_of(m).as_ref() == Some(&expected))
        .await;
}

#[tokio::test]
async fn the_real_program_serves_the_real_server() {
    let (data, folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let key = CompanionKey::load_or_create(folder.path()).unwrap();
    let declared = key.public_key().to_hex();
    let admin = Client::new();
    let extra = format!("{CHANNELS}[playback]\ncompanion_key = \"{declared}\"\n");
    let config = common::config_with_admin(&admin, &extra);
    let options = disvoice_server::ServerOptions {
        clock: Arc::new(ManualClock::new(disvoice_protocol::Timestamp(
            1_700_000_000_000,
        ))),
        ..common::options(config, data.path())
    };
    let server = start_server(options).await.unwrap();
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;

    let link = Link {
        address: address.to_string().parse().unwrap(),
        key,
        delays: Delays {
            lost: Duration::from_millis(20),
            lost_most: Duration::from_millis(50),
            ..Delays::default()
        },
    };
    let extractor = Arc::new(FakeExtractor(watch::Sender::new(ready())));
    let sounds = Sounds::new(
        extractor,
        &folder.path().join("sounds"),
        SoundLimits::default(),
    );
    let sounds = Arc::new(sounds.unwrap());
    let program = tokio::spawn(async move { link.run(&sounds).await });
    let version = music_common::version(env!("CARGO_PKG_VERSION"));
    let yt_dlp = music_common::version("2026.12.22");
    until(&mut root, &CompanionState::Ready { version, yt_dlp }).await;

    let mut alice = Session::open(address, &Client::new(), "alice").await;
    assert_eq!(alice.server.features.music, FeatureState::Enabled);
    let (salon, general) = (alice.channel("salon"), alice.channel("général"));
    join(&mut alice, salon).await.unwrap();
    let id = accepted(&mut alice, search("un titre")).await;
    let results = results(&mut alice, id).await.unwrap();
    assert_eq!(results[0].title.as_str(), "un titre");
    let id = accepted(&mut alice, music(general, "aaaaaaaaaaa")).await;
    assert_eq!(queued(&mut alice, id).await, Ok((0, 1, 1)));
    let id = accepted(&mut alice, music(general, UNKNOWN)).await;
    assert_eq!(queued(&mut alice, id).await, Err(PlaybackFailure::NotFound));
    let id = accepted(&mut alice, start(general, PlaybackMedia::Music, playlist())).await;
    // Her share, out of the 200 videos listed (F519).
    assert_eq!(queued(&mut alice, id).await, Ok((1, 99, 480)));

    program.abort();
    until(&mut root, &CompanionState::Absent).await;
    server.shutdown().await;
}
