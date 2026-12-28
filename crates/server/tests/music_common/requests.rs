//! What the members ask, what reaches the program, and its answers.

use disvoice_protocol::companion::{FoundVideo, FoundVideos, ListedVideo, ListedVideos};
use disvoice_protocol::companion::{FromCompanion, ToCompanion};
use disvoice_protocol::{
    ChannelId, PLAYBACK_PAGE_SIZE, PlaybackEvent, PlaybackFailure, PlaybackMedia, PlaybackRequest,
    PlaybackResult, PlaybackSearch, PlaybackTarget, PlaylistId, RequestId, ServerMessage, VideoId,
};

use super::{Program, lasts, text};
use crate::files_common::Session;
use crate::play_common::{Bench, acked, send};

/// What a launch became: place of the first entry, how many were added, how
/// many were asked for.
pub type Queued = Result<(u64, u64, u32), PlaybackFailure>;

/// `start_playback`, from this text channel.
pub fn start(
    text_channel_id: ChannelId,
    media: PlaybackMedia,
    target: PlaybackTarget,
) -> PlaybackRequest {
    PlaybackRequest::StartPlayback {
        text_channel_id,
        media,
        target,
    }
}

/// `start_playback` of the sound of this video.
pub fn music(text_channel_id: ChannelId, video: &str) -> PlaybackRequest {
    let video_id = VideoId::new(video).unwrap();
    let target = PlaybackTarget::Video { video_id };
    start(text_channel_id, PlaybackMedia::Music, target)
}

/// The playlist of the tests.
pub fn playlist() -> PlaybackTarget {
    let playlist_id = PlaylistId::new("PLune-liste").unwrap();
    PlaybackTarget::Playlist { playlist_id }
}

/// `search_playback`.
pub fn search(text: &str) -> PlaybackRequest {
    let text = PlaybackSearch::new(text).unwrap();
    PlaybackRequest::SearchPlayback { text }
}

/// Sends a launch or a search, which is acknowledged; its number.
pub async fn accepted(session: &mut Session, request: PlaybackRequest) -> u32 {
    let id = send(session, request).await;
    acked(session, id).await.0.expect("acknowledged");
    id
}

/// What became of the launch `id`.
pub async fn queued(session: &mut Session, id: u32) -> Queued {
    loop {
        match session.next().await {
            ServerMessage::Playback(PlaybackEvent::PlaybackQueued {
                request_id,
                position,
                added,
                requested,
            }) if request_id.0 == id => return Ok((position.get(), added.get(), requested)),
            ServerMessage::Playback(PlaybackEvent::PlaybackFailed { request_id, reason })
                if request_id.0 == id =>
            {
                return Err(reason);
            }
            _ => {}
        }
    }
}

/// Launches the music, or the video, of this title from "général"; what became
/// of it. The program says that it lasts ten minutes. Long enough after the one
/// before for the rate of a member never to stop it.
pub async fn launched(
    bench: &Bench,
    program: &mut Program,
    session: &mut Session,
    (media, title): (PlaybackMedia, &str),
) -> Queued {
    bench.clock.advance_seconds(7);
    let video_id = bench.youtube.video(title);
    let target = PlaybackTarget::Video { video_id };
    let request = start(bench.channel("général"), media, target);
    let id = accepted(session, request).await;
    program.describe(title, 600).await;
    queued(session, id).await
}

/// What the search `id` found.
pub async fn results(
    session: &mut Session,
    id: u32,
) -> Result<Vec<PlaybackResult>, PlaybackFailure> {
    loop {
        match session.next().await {
            ServerMessage::Playback(PlaybackEvent::PlaybackSearchResults {
                request_id,
                results,
            }) if request_id.0 == id => return Ok(results.into_inner()),
            ServerMessage::Playback(PlaybackEvent::PlaybackFailed { request_id, reason })
                if request_id.0 == id =>
            {
                return Err(reason);
            }
            _ => {}
        }
    }
}

/// One result.
pub fn found(video: &str, title: &str, seconds: u64) -> FoundVideo {
    FoundVideo {
        video_id: VideoId::new(video).unwrap(),
        title: text(title),
        channel: text("Une chaîne"),
        duration_ms: lasts(seconds),
    }
}

/// Entries of a playlist, "Titre 1" and so on, of these durations in seconds:
/// a single part of an answer.
pub fn listed(durations: &[Option<u64>]) -> ListedVideos {
    ListedVideos::new(videos(durations)).unwrap()
}

/// The same, however many they are.
pub fn videos(durations: &[Option<u64>]) -> Vec<ListedVideo> {
    let videos = durations.iter().enumerate().map(|(rank, seconds)| {
        let video = format!("liste{:06}", rank + 1);
        ListedVideo {
            video_id: VideoId::new(video).unwrap(),
            title: text(&format!("Titre {}", rank + 1)),
            duration_ms: seconds.map(lasts),
        }
    });
    videos.collect()
}

/// The answer to `list`: these videos, 50 in each part.
pub fn parts(request_id: RequestId, videos: Vec<ListedVideo>, total: u32) -> Vec<FromCompanion> {
    let mut pages: Vec<_> = videos.chunks(PLAYBACK_PAGE_SIZE).collect();
    if pages.is_empty() {
        pages.push(&[]);
    }
    let count = pages.len();
    let part = |(rank, page): (usize, &[ListedVideo])| FromCompanion::Listed {
        request_id,
        title: Some(text("Une playlist")),
        videos: ListedVideos::new(page.to_vec()).unwrap(),
        total,
        last: rank + 1 == count,
    };
    pages.into_iter().enumerate().map(part).collect()
}

impl Program {
    /// Reads `describe`: its number and the video.
    pub async fn asked_video(&mut self) -> (RequestId, String) {
        match self.next().await {
            ToCompanion::Describe {
                request_id,
                video_id,
            } => (request_id, video_id.as_str().to_owned()),
            other => panic!("describe expected: {other:?}"),
        }
    }

    /// Reads `describe` and gives this title and this duration in seconds.
    pub async fn describe(&mut self, title: &str, seconds: u64) {
        let (request_id, _) = self.asked_video().await;
        self.send(&FromCompanion::Described {
            request_id,
            title: text(title),
            duration_ms: lasts(seconds),
        })
        .await;
    }

    /// Reads `search`: its number and the title.
    pub async fn asked_search(&mut self) -> (RequestId, String) {
        match self.next().await {
            ToCompanion::Search { request_id, text } => (request_id, text.as_str().to_owned()),
            other => panic!("search expected: {other:?}"),
        }
    }

    /// Reads `search` and gives these results.
    pub async fn find(&mut self, results: Vec<FoundVideo>) {
        let (request_id, _) = self.asked_search().await;
        let results = FoundVideos::new(results).unwrap();
        self.send(&FromCompanion::Found {
            request_id,
            results,
        })
        .await;
    }

    /// Reads `list`; its number.
    pub async fn asked_list(&mut self) -> RequestId {
        let ToCompanion::List {
            request_id, limit, ..
        } = self.next().await
        else {
            panic!("list expected");
        };
        assert_eq!(limit.get(), 200);
        request_id
    }

    /// Reads `list` and gives the first entries of a playlist of this length.
    pub async fn list(&mut self, durations: &[Option<u64>], total: u32) {
        let request_id = self.asked_list().await;
        for part in parts(request_id, videos(durations), total) {
            self.send(&part).await;
        }
    }
}
