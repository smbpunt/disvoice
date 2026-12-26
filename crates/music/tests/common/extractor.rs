//! Fake extractor: fixed answers, given when the test wants.

use std::sync::atomic::{AtomicUsize, Ordering};

use disvoice_music::{Description, Extractor, Listing};
use disvoice_protocol::companion::{
    CompanionFailure, CompanionHealth, FoundVideo, FoundVideos, ListedVideo, ListedVideos,
    SourceText,
};
use disvoice_protocol::{PlaybackCount, PlaybackDuration, PlaybackSearch, PlaylistId, VideoId};
use tokio::sync::{Semaphore, watch};

use super::server::version;

/// Video whose description waits for [`FakeExtractor::release`].
pub const SLOW: &str = "slowslowslo";
/// Video that does not exist.
pub const UNKNOWN: &str = "unknownunkn";

pub struct FakeExtractor {
    health: watch::Sender<CompanionHealth>,
    release: Semaphore,
    /// Slow requests in progress.
    pub waiting: AtomicUsize,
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
        let video = ListedVideo {
            video_id: VideoId::new("aaaaaaaaaaa").unwrap(),
            title: text(playlist.as_str()),
            duration_ms: None,
        };
        Ok(Listing {
            videos: ListedVideos::new(vec![video; limit.get() as usize]).unwrap(),
            total: 80,
        })
    }

    fn health(&self) -> watch::Receiver<CompanionHealth> {
        self.health.subscribe()
    }
}
