//! Fake extractor: fixed answers, given when the test wants.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use disvoice_music::{Description, Extractor, Listing, SoundPart};
use disvoice_protocol::companion::{
    CompanionFailure, CompanionHealth, FoundVideo, FoundVideos, ListedVideo, SourceText,
};
use disvoice_protocol::{
    MAX_PLAYBACK_MS, MAX_SOURCE_TEXT_CHARS, PlaybackCount, PlaybackDuration, PlaybackSearch,
    PlaylistId, VideoId,
};
use tokio::sync::{Semaphore, mpsc, watch};

use super::server::version;

/// Video whose description waits for [`FakeExtractor::release`].
pub const SLOW: &str = "slowslowslo";
/// Video that does not exist.
pub const UNKNOWN: &str = "unknownunkn";

/// Playlist whose name and titles are the longest there are.
pub const LONGEST: &str = "PLlongest";
/// Playlist without any video.
pub const EMPTY: &str = "PLempty";

/// What happens during the download of a sound.
#[derive(Clone)]
pub enum Step {
    /// The file starts, or starts again; duration in milliseconds.
    Start(u64),
    /// Bytes of the file.
    Bytes(Vec<u8>),
    /// Waits for [`FakeExtractor::release`].
    Wait,
    /// The download fails.
    Fail(CompanionFailure),
}

pub struct FakeExtractor {
    health: watch::Sender<CompanionHealth>,
    release: Semaphore,
    /// Slow requests in progress.
    pub waiting: AtomicUsize,
    sounds: Mutex<HashMap<String, Vec<Step>>>,
    /// Downloads in progress.
    downloading: AtomicUsize,
    /// Downloads started so far.
    downloads: AtomicUsize,
}

/// Counts a slow request, abandoned or not.
struct Waiting<'a>(&'a AtomicUsize);

impl<'a> Waiting<'a> {
    fn new(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count)
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn ready() -> CompanionHealth {
    CompanionHealth::Ready {
        yt_dlp: version("2026.12.22"),
    }
}

pub fn text(text: &str) -> SourceText {
    SourceText::new(text).unwrap()
}

pub fn minute() -> PlaybackDuration {
    PlaybackDuration::new(60_000).unwrap()
}

impl FakeExtractor {
    pub fn new() -> Self {
        Self {
            health: watch::channel(ready()).0,
            release: Semaphore::new(0),
            waiting: AtomicUsize::new(0),
            sounds: Mutex::default(),
            downloading: AtomicUsize::new(0),
            downloads: AtomicUsize::new(0),
        }
    }

    pub fn announce(&self, health: CompanionHealth) {
        self.health.send_replace(health);
    }

    /// Lets one slow request end.
    pub fn release(&self) {
        self.release.add_permits(1);
    }

    pub fn waiting(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }

    /// Says how the sound of `video` comes, from the next download on.
    pub fn sound_is(&self, video: &str, steps: Vec<Step>) {
        self.sounds.lock().unwrap().insert(video.to_owned(), steps);
    }

    pub fn downloading(&self) -> usize {
        self.downloading.load(Ordering::SeqCst)
    }

    pub fn downloads(&self) -> usize {
        self.downloads.load(Ordering::SeqCst)
    }
}

impl Extractor for FakeExtractor {
    async fn describe(&self, video: &VideoId) -> Result<Description, CompanionFailure> {
        if video.as_str() == UNKNOWN {
            return Err(CompanionFailure::NotFound);
        }
        if video.as_str() == SLOW {
            let _waiting = Waiting::new(&self.waiting);
            self.release.acquire().await.unwrap().forget();
        }
        Ok(Description {
            title: text(video.as_str()),
            duration_ms: minute(),
        })
    }

    async fn search(&self, searched: &PlaybackSearch) -> Result<FoundVideos, CompanionFailure> {
        let found = FoundVideo {
            video_id: VideoId::new("aaaaaaaaaaa").unwrap(),
            title: text(searched.as_str()),
            channel: text("A channel"),
            duration_ms: minute(),
        };
        Ok(FoundVideos::new(vec![found]).unwrap())
    }

    async fn list(
        &self,
        playlist: &PlaylistId,
        limit: PlaybackCount,
    ) -> Result<Listing, CompanionFailure> {
        let name = match playlist.as_str() {
            LONGEST => "😀".repeat(MAX_SOURCE_TEXT_CHARS),
            other => other.to_owned(),
        };
        let count = match playlist.as_str() {
            EMPTY => 0,
            _ => limit.get(),
        };
        let video = |rank| ListedVideo {
            video_id: VideoId::new(format!("aaaaaaaa{rank:03}")).unwrap(),
            title: text(&name),
            duration_ms: PlaybackDuration::new(MAX_PLAYBACK_MS).ok(),
        };
        Ok(Listing {
            title: Some(text(&name)),
            videos: (0..count).map(video).collect(),
            total: 480,
        })
    }

    async fn sound(
        &self,
        video: &VideoId,
        parts: mpsc::Sender<SoundPart>,
    ) -> Result<(), CompanionFailure> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        let _downloading = Waiting::new(&self.downloading);
        let steps = self.sounds.lock().unwrap().get(video.as_str()).cloned();
        for step in steps.ok_or(CompanionFailure::NotFound)? {
            let part = match step {
                Step::Start(millis) => SoundPart::Start(PlaybackDuration::new(millis).unwrap()),
                Step::Bytes(bytes) => SoundPart::Bytes(bytes),
                Step::Wait => {
                    self.release.acquire().await.unwrap().forget();
                    continue;
                }
                Step::Fail(reason) => return Err(reason),
            };
            let sent = parts.send(part).await;
            sent.map_err(|_| CompanionFailure::Internal)?;
        }
        Ok(())
    }

    fn health(&self) -> watch::Receiver<CompanionHealth> {
        self.health.subscribe()
    }
}
