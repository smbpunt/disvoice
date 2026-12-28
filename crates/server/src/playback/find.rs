//! What a launch finds out before it reaches the queue (F515, F519, F520): the
//! titles, the durations when the music program is there, and what is refused.

use std::time::Duration;

use disvoice_protocol::companion::CompanionFailure;
use disvoice_protocol::{
    MAX_MUSIC_MS, PlaybackDuration, PlaybackFailure, PlaybackMedia, PlaybackResults,
    PlaybackSearch, PlaylistId, PreviewTitle, VideoId,
};

use super::handle::Playlist;
use super::youtube::Youtube;
use crate::music::{Listing, Music, MusicError};

/// How long a video launched by its link waits for the music program, which
/// only tells more about it: beyond, it is launched as without the program.
const CHECK_LIMIT: Duration = Duration::from_secs(15);

/// What someone wants to launch.
#[derive(Debug, Clone)]
pub(super) enum Wanted {
    /// A video in the player of each viewer.
    Video(VideoId),
    /// The sound of a video.
    Music(VideoId),
    /// A playlist, as music or as videos.
    Playlist(PlaybackMedia, PlaylistId),
}

impl Wanted {
    /// How its entries are played.
    pub(super) fn media(&self) -> PlaybackMedia {
        match self {
            Wanted::Video(_) => PlaybackMedia::Video,
            Wanted::Music(_) => PlaybackMedia::Music,
            Wanted::Playlist(media, _) => *media,
        }
    }
}

/// Entry found, with a title already cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Item {
    pub(super) video_id: VideoId,
    pub(super) title: PreviewTitle,
    /// `None`: the viewers will tell.
    pub(super) duration: Option<PlaybackDuration>,
}

/// What there is to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Found {
    /// At least one, in order.
    pub(super) items: Vec<Item>,
    /// How many were asked for: the length of the playlist, or 1.
    pub(super) requested: u32,
    /// The playlist they come from; `None`: launched alone.
    pub(super) playlist: Option<Playlist>,
}

impl Found {
    fn one(item: Item) -> Self {
        Self {
            items: vec![item],
            requested: 1,
            playlist: None,
        }
    }
}

/// Where the launches and the searches look. Cheap to clone.
#[derive(Clone)]
pub(super) struct Finder {
    pub(super) youtube: Youtube,
    pub(super) music: Music,
}

impl Finder {
    /// Finds out what `wanted` designates.
    pub(super) async fn find(&self, wanted: Wanted) -> Result<Found, PlaybackFailure> {
        match wanted {
            Wanted::Video(video) => self.video(video).await.map(Found::one),
            Wanted::Music(video) => self.piece(video).await.map(Found::one),
            Wanted::Playlist(media, playlist) => {
                let listing = self.music.list(playlist.clone()).await.map_err(told)?;
                playlist_items(media, playlist, listing)
            }
        }
    }

    /// The first results for this title (F517).
    pub(super) async fn search(
        &self,
        text: PlaybackSearch,
    ) -> Result<PlaybackResults, PlaybackFailure> {
        self.music.search(text).await.map_err(told)
    }

    /// YouTube says whether the video can play elsewhere, the music program
    /// the rest: the first refusal is enough.
    async fn video(&self, video_id: VideoId) -> Result<Item, PlaybackFailure> {
        let title = self.youtube.title(&video_id);
        let (title, duration) = tokio::try_join!(title, self.check(&video_id))?;
        Ok(Item {
            video_id,
            title,
            duration,
        })
    }

    /// Duration of a video, `None` if the music program does not tell; what it
    /// knows for sure refuses the video (F520).
    async fn check(&self, video: &VideoId) -> Result<Option<PlaybackDuration>, PlaybackFailure> {
        let described = self.music.describe_within(video.clone(), CHECK_LIMIT);
        match described.await {
            Ok(described) => Ok(Some(described.duration)),
            Err(error) => match error {
                MusicError::Failed(
                    CompanionFailure::NotFound
                    | CompanionFailure::Live
                    | CompanionFailure::AdultsOnly
                    | CompanionFailure::TooLong,
                ) => Err(told(error)),
                // It has no sound for this video, or does not work: the
                // player can still have an image.
                MusicError::Failed(
                    CompanionFailure::NotPlayable
                    | CompanionFailure::UnsupportedAudio
                    | CompanionFailure::AddressRefused { .. }
                    | CompanionFailure::YoutubeUnavailable
                    | CompanionFailure::Internal,
                )
                | MusicError::Absent
                | MusicError::Busy
                | MusicError::Late => Ok(None),
            },
        }
    }

    async fn piece(&self, video_id: VideoId) -> Result<Item, PlaybackFailure> {
        let described = self.music.describe(video_id.clone()).await.map_err(told)?;
        if !fits(PlaybackMedia::Music, described.duration) {
            return Err(PlaybackFailure::TooLong);
        }
        Ok(Item {
            video_id,
            title: described.title,
            duration: Some(described.duration),
        })
    }
}

/// Is it short enough (F519)? The type of a duration already bounds a video.
fn fits(media: PlaybackMedia, duration: PlaybackDuration) -> bool {
    match media {
        PlaybackMedia::Music => duration.get() <= MAX_MUSIC_MS,
        PlaybackMedia::Video => true,
    }
}

/// The videos of a playlist that can be launched. Those that are too long, and
/// those without a duration, private or deleted, are left out, but count in the
/// length of the playlist.
fn playlist_items(
    media: PlaybackMedia,
    id: PlaylistId,
    listing: Listing,
) -> Result<Found, PlaybackFailure> {
    let Listing {
        title,
        videos,
        total,
    } = listing;
    let mut too_long = false;
    let mut items = Vec::new();
    for (video_id, title, duration) in videos {
        match duration {
            Some(known) if fits(media, known) => items.push(Item {
                video_id,
                title,
                duration,
            }),
            Some(_) => too_long = true,
            None => {}
        }
    }
    if !items.is_empty() {
        Ok(Found {
            items,
            requested: total,
            playlist: Some(Playlist { id, title }),
        })
    } else if too_long {
        Err(PlaybackFailure::TooLong)
    } else {
        Err(PlaybackFailure::NotFound)
    }
}

/// What the requester is told of a failure of the music program.
fn told(error: MusicError) -> PlaybackFailure {
    tracing::info!("request to the music program failed: {error}");
    match error {
        MusicError::Absent => PlaybackFailure::MusicUnavailable,
        // They are told to wait, which is what there is to do.
        MusicError::Busy => PlaybackFailure::RateLimited,
        MusicError::Late => PlaybackFailure::YoutubeUnavailable,
        MusicError::Failed(reason) => match reason {
            CompanionFailure::NotFound => PlaybackFailure::NotFound,
            CompanionFailure::NotPlayable | CompanionFailure::UnsupportedAudio => {
                PlaybackFailure::NotPlayable
            }
            CompanionFailure::Live => PlaybackFailure::Live,
            CompanionFailure::AdultsOnly => PlaybackFailure::AdultsOnly,
            CompanionFailure::TooLong => PlaybackFailure::TooLong,
            CompanionFailure::AddressRefused { retry_in_ms } => {
                PlaybackFailure::YoutubeRefuses { retry_in_ms }
            }
            CompanionFailure::YoutubeUnavailable => PlaybackFailure::YoutubeUnavailable,
            CompanionFailure::Internal => PlaybackFailure::MusicUnavailable,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 3_600_000;

    fn listing(durations: &[Option<u64>], total: u32) -> Listing {
        let videos = durations.iter().map(|ms| {
            let title = PreviewTitle::new("Un titre").unwrap();
            let duration = ms.map(|ms| PlaybackDuration::new(ms).unwrap());
            (VideoId::new("aaaaaaaaaaa").unwrap(), title, duration)
        });
        Listing {
            title: None,
            videos: videos.collect(),
            total,
        }
    }

    /// F519: what cannot be launched is left out and still counted; nothing
    /// left says why.
    #[test]
    fn a_playlist_gives_what_can_be_launched() {
        use PlaybackMedia::{Music, Video};
        let playlist_items = |media, listing| {
            playlist_items(media, PlaylistId::new("PLune-liste").unwrap(), listing)
        };
        let durations = [None, Some(6 * HOUR), Some(6 * HOUR + 1), Some(12 * HOUR)];
        for (media, kept) in [(Music, vec![6 * HOUR]), (Video, vec![6, 6, 12])] {
            let found = playlist_items(media, listing(&durations, 80)).unwrap();
            assert_eq!(found.requested, 80);
            assert_eq!(found.items.len(), kept.len(), "{media:?}");
        }
        let failed = |durations: &[_]| playlist_items(Music, listing(durations, 9)).unwrap_err();
        assert_eq!(failed(&[]), PlaybackFailure::NotFound);
        assert_eq!(failed(&[None, None]), PlaybackFailure::NotFound);
        let long = [None, Some(7 * HOUR)];
        assert_eq!(failed(&long), PlaybackFailure::TooLong);
    }
}
