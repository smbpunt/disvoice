//! What the server keeps of an answer of the music program (F547): titles and
//! names cleaned like the texts of a link preview, and only the numbers that
//! make sense. The program repeats what strangers wrote on YouTube. Pure.

use disvoice_protocol::companion::{CompanionFailure, FoundVideos, ListedVideos, SourceText};
use disvoice_protocol::{
    PlaybackDuration, PlaybackResult, PlaybackResults, PreviewLabel, PreviewTitle, VideoId,
};

use crate::link_preview::text::clean;

/// Shown when nothing is left of the name of a YouTube channel.
const UNKNOWN_CHANNEL: &str = "YouTube";

/// Answer of the program, still as it says it.
#[derive(Debug)]
pub(super) enum Answer {
    /// `described`.
    Described {
        title: SourceText,
        duration: PlaybackDuration,
    },
    /// `found`.
    Found(FoundVideos),
    /// `listed`.
    Listed {
        videos: ListedVideos,
        total: u32,
        last: bool,
    },
    /// `failed`.
    Failed(CompanionFailure),
}

/// Title and duration of a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Description {
    /// Its title.
    pub(crate) title: PreviewTitle,
    /// Its duration.
    pub(crate) duration: PlaybackDuration,
}

/// First videos of a playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Listing {
    /// Each with its title and its duration, `None` if the playlist gives
    /// none: a private or deleted video.
    pub(crate) videos: Vec<(VideoId, PreviewTitle, Option<PlaybackDuration>)>,
    /// Length of the whole playlist, at least that of `videos`.
    pub(crate) total: u32,
}

/// The description of `video`.
pub(super) fn description(
    video: &VideoId,
    raw: &SourceText,
    duration: PlaybackDuration,
) -> Option<Description> {
    let title = title(video, raw)?;
    Some(Description { title, duration })
}

/// The results of a search.
pub(super) fn results(found: FoundVideos) -> Option<PlaybackResults> {
    let results = found.into_inner().into_iter().map(|one| {
        Some(PlaybackResult {
            title: title(&one.video_id, &one.title)?,
            channel: channel(&one.channel)?,
            video_id: one.video_id,
            duration_ms: one.duration_ms,
        })
    });
    PlaybackResults::new(results.collect::<Option<_>>()?).ok()
}

/// The beginning of a playlist; `None` if it says that it is shorter than what
/// it gives.
pub(super) fn listing(videos: ListedVideos, total: u32) -> Option<Listing> {
    if videos.as_slice().len() as u64 > u64::from(total) {
        return None;
    }
    let videos = videos.into_inner().into_iter().map(|one| {
        let title = title(&one.video_id, &one.title)?;
        Some((one.video_id, title, one.duration_ms))
    });
    Some(Listing {
        videos: videos.collect::<Option<_>>()?,
        total,
    })
}

/// The cleaned title, or the identifier of the video if nothing is left.
fn title(video: &VideoId, raw: &SourceText) -> Option<PreviewTitle> {
    clean(raw.as_str()).or_else(|| PreviewTitle::new(video.as_str()).ok())
}

fn channel(raw: &SourceText) -> Option<PreviewLabel> {
    clean(raw.as_str()).or_else(|| PreviewLabel::new(UNKNOWN_CHANNEL).ok())
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::companion::{FoundVideo, ListedVideo};
    use disvoice_protocol::{MAX_PREVIEW_LABEL_CHARS, MAX_PREVIEW_TITLE_CHARS};

    use super::*;

    /// Nothing visible in it, though it is not made of blanks.
    const EMPTY: &str = "\u{202e}\u{200b}";

    fn video() -> VideoId {
        VideoId::new("-aaaaaaaaa_").unwrap()
    }

    fn text(text: &str) -> SourceText {
        SourceText::new(text).unwrap()
    }

    fn minute() -> PlaybackDuration {
        PlaybackDuration::new(60_000).unwrap()
    }

    /// F547: cleaned and cut, never interpreted; a text made of nothing is
    /// replaced.
    #[test]
    fn texts_are_cleaned() {
        let long = "é".repeat(200);
        for (raw, expected) in [
            ("<b>@tous</b> \u{202e} !play", "<b>@tous</b> !play"),
            (EMPTY, "-aaaaaaaaa_"),
        ] {
            let got = description(&video(), &text(raw), minute()).unwrap();
            assert_eq!((got.title.as_str(), got.duration), (expected, minute()));
        }
        let cut = description(&video(), &text(&long), minute()).unwrap();
        assert_eq!(cut.title.as_str().chars().count(), MAX_PREVIEW_TITLE_CHARS);

        let found = |channel: &str| FoundVideo {
            video_id: video(),
            title: text(EMPTY),
            channel: text(channel),
            duration_ms: minute(),
        };
        let found = FoundVideos::new(vec![found(EMPTY), found(&long)]).unwrap();
        let results = results(found).unwrap().into_inner();
        assert_eq!(results[0].title.as_str(), "-aaaaaaaaa_");
        assert_eq!(results[0].channel.as_str(), "YouTube");
        let channel = results[1].channel.as_str().chars().count();
        assert_eq!(channel, MAX_PREVIEW_LABEL_CHARS);
    }

    /// F547: a playlist is not shorter than its beginning.
    #[test]
    fn a_playlist_is_as_long_as_it_says() {
        let listed = |count: usize| {
            let one = ListedVideo {
                video_id: video(),
                title: text("Un titre"),
                duration_ms: None,
            };
            ListedVideos::new(vec![one; count]).unwrap()
        };
        assert_eq!(listing(listed(3), 2), None);
        assert_eq!(listing(listed(3), 3).unwrap().videos.len(), 3);
        assert_eq!(listing(listed(0), 0).unwrap().total, 0);
        assert_eq!(listing(listed(1), u32::MAX).unwrap().total, u32::MAX);
    }
}
