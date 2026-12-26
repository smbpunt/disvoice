//! What the program knows how to ask YouTube: `yt-dlp` for real, a fake in
//! the tests of the connection.

use std::future::Future;

use disvoice_protocol::companion::{
    CompanionFailure, CompanionHealth, FoundVideos, ListedVideos, SourceText,
};
use disvoice_protocol::{PlaybackCount, PlaybackDuration, PlaybackSearch, PlaylistId, VideoId};
use tokio::sync::watch;

/// Title and duration of a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    /// Title.
    pub title: SourceText,
    /// Duration.
    pub duration_ms: PlaybackDuration,
}

/// First entries of a playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// Entries, in the order of the playlist.
    pub videos: ListedVideos,
    /// Length of the whole playlist.
    pub total: u32,
}

/// Source of the answers of the program. Dropping the future of a request
/// abandons it, and stops whatever it started.
pub trait Extractor: Send + Sync + 'static {
    /// Title and duration of a video.
    fn describe(
        &self,
        video: &VideoId,
    ) -> impl Future<Output = Result<Description, CompanionFailure>> + Send;

    /// First results of a search, without live streams.
    fn search(
        &self,
        text: &PlaybackSearch,
    ) -> impl Future<Output = Result<FoundVideos, CompanionFailure>> + Send;

    /// First entries of a playlist, `limit` at most.
    fn list(
        &self,
        playlist: &PlaylistId,
        limit: PlaybackCount,
    ) -> impl Future<Output = Result<Listing, CompanionFailure>> + Send;

    /// State announced to the server, and its changes (F546).
    fn health(&self) -> watch::Receiver<CompanionHealth>;
}
