//! What the program knows how to ask YouTube: `yt-dlp` for real, a fake in
//! the tests of the connection.

use std::future::Future;

use disvoice_protocol::companion::{
    CompanionFailure, CompanionHealth, FoundVideos, ListedVideo, SourceText,
};
use disvoice_protocol::{PlaybackCount, PlaybackDuration, PlaybackSearch, PlaylistId, VideoId};
use tokio::sync::{mpsc, watch};

use crate::ytdlp::RefusalWatch;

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
    /// Name of the playlist; `None`: not known.
    pub title: Option<SourceText>,
    /// Entries, in the order of the playlist, however many they are.
    pub videos: Vec<ListedVideo>,
    /// Length of the whole playlist.
    pub total: u32,
}

/// Part of the WebM file of a sound.
#[derive(Debug)]
pub enum SoundPart {
    /// The file starts here, or starts again from its first byte, after a
    /// link that YouTube refused in the middle.
    Start(PlaybackDuration),
    /// Its next bytes.
    Bytes(Vec<u8>),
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

    /// Downloads the sound of a video, given part by part as it comes. `Ok`
    /// only if it is there to its last byte. Nobody receives any more: the
    /// download stops.
    fn sound(
        &self,
        video: &VideoId,
        parts: mpsc::Sender<SoundPart>,
    ) -> impl Future<Output = Result<(), CompanionFailure>> + Send;

    /// State announced to the server, and its changes (F546), without the
    /// refusals of YouTube.
    fn health(&self) -> watch::Receiver<CompanionHealth>;

    /// Does YouTube refuse this machine, and for how long (F564)? Never, for a
    /// source that does not ask it anything.
    fn refusal(&self) -> RefusalWatch {
        RefusalWatch::never()
    }
}
