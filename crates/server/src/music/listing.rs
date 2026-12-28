//! A playlist, listed by the music program in several parts (F519, F547): put
//! together as they come, never past what was asked for. Pure.

use disvoice_protocol::companion::{ListedVideos, SourceText};
use disvoice_protocol::{MAX_PLAYBACK_QUEUE, PlaybackDuration, PreviewTitle, VideoId};

use super::answer;
use crate::link_preview::text::clean;

/// Videos asked for of a playlist: as many as a queue takes. A person adds
/// fewer of them; the others take the place of those that are left out.
pub(super) const ASKED: usize = MAX_PLAYBACK_QUEUE;

/// `listed`: one part, still as the program says it.
#[derive(Debug)]
pub(super) struct Part {
    pub(super) title: Option<SourceText>,
    pub(super) videos: ListedVideos,
    pub(super) total: u32,
    /// Is the answer over with it?
    pub(super) last: bool,
}

/// First videos of a playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Listing {
    /// Name of the playlist, cleaned; `None`: not known.
    pub(crate) title: Option<PreviewTitle>,
    /// Each with its title and its duration, `None` if the playlist gives
    /// none: a private or deleted video.
    pub(crate) videos: Vec<(VideoId, PreviewTitle, Option<PlaybackDuration>)>,
    /// Length of the whole playlist, at least that of `videos`.
    pub(crate) total: u32,
}

/// What came of a playlist so far; `None`: nothing yet.
#[derive(Debug, Default)]
pub(super) struct Gathered(Option<Listing>);

/// What a part makes of the answer.
#[derive(Debug)]
pub(super) enum Progress {
    /// Another part is to come.
    More(Gathered),
    /// It is whole.
    Whole(Listing),
}

impl Gathered {
    /// Adds the next part; `None` if it makes no sense: it does not say the
    /// same playlist as the ones before, goes past what was asked for or past
    /// the length it gives, or brings nothing and still announces another one.
    pub(super) fn add(self, part: Part) -> Option<Progress> {
        let Part {
            title,
            videos,
            total,
            last,
        } = part;
        if videos.as_slice().is_empty() && !last {
            return None;
        }
        let title = title.and_then(|title| clean(title.as_str()));
        let mut listing = match self.0 {
            Some(before) if (&before.title, before.total) == (&title, total) => before,
            Some(_) => return None,
            None => Listing {
                title,
                videos: Vec::new(),
                total,
            },
        };
        for video in videos.into_inner() {
            let title = answer::title(&video.video_id, &video.title)?;
            let one = (video.video_id, title, video.duration_ms);
            listing.videos.push(one);
        }
        let count = listing.videos.len();
        if count > ASKED || count as u64 > u64::from(total) {
            return None;
        }
        Some(match last {
            true => Progress::Whole(listing),
            false => Progress::More(Gathered(Some(listing))),
        })
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::companion::ListedVideo;

    use super::*;

    fn part(name: Option<&str>, count: usize, total: u32, last: bool) -> Part {
        let text = |text: &str| SourceText::new(text).unwrap();
        let one = ListedVideo {
            video_id: VideoId::new("-aaaaaaaaa_").unwrap(),
            title: text("Un titre"),
            duration_ms: None,
        };
        Part {
            title: name.map(text),
            videos: ListedVideos::new(vec![one; count]).unwrap(),
            total,
            last,
        }
    }

    /// The parts, each of so many videos, the last one said to be so.
    fn listed(total: u32, counts: &[usize]) -> Option<Listing> {
        let mut gathered = Gathered::default();
        for (rank, count) in counts.iter().enumerate() {
            let last = rank + 1 == counts.len();
            match gathered.add(part(Some("Une liste"), *count, total, last))? {
                Progress::More(more) => gathered = more,
                Progress::Whole(listing) => return Some(listing),
            }
        }
        panic!("never over")
    }

    /// F547: a playlist is not shorter than what it gives, and gives no more
    /// than what was asked for, in one part or in many.
    #[test]
    fn a_playlist_is_as_long_as_it_says() {
        for (total, counts, videos) in [
            (0, &[0][..], 0),
            (3, &[3], 3),
            (u32::MAX, &[1], 1),
            (180, &[50, 50, 50, 30], 180),
            (480, &[50, 50, 50, 50], 200),
            (480, &[50, 0], 50),
        ] {
            let listing = listed(total, counts).unwrap();
            assert_eq!(listing.videos.len(), videos, "{counts:?}");
            assert_eq!(listing.total, total);
        }
        assert_eq!(listed(2, &[3]), None);
        assert_eq!(listed(99, &[50, 50]), None);
        assert_eq!(listed(480, &[50, 50, 50, 50, 1]), None, "too many");
        assert_eq!(listed(480, &[50, 0, 50]), None, "nothing, and more");
    }

    /// F547: the parts of an answer say the same playlist.
    #[test]
    fn the_parts_say_the_same_playlist() {
        for (name, total, accepted) in [
            (Some("Une liste"), 80, true),
            (Some("Une autre"), 80, false),
            (None, 80, false),
            (Some("Une liste"), 81, false),
        ] {
            let first = Gathered::default().add(part(Some("Une liste"), 50, 80, false));
            let Some(Progress::More(gathered)) = first else {
                panic!("{first:?}")
            };
            let whole = gathered.add(part(name, 30, total, true));
            assert_eq!(whole.is_some(), accepted, "{name:?}, {total}");
        }
    }

    /// F563: the name of a playlist is cleaned like any title; one made of
    /// nothing is not known.
    #[test]
    fn the_name_of_a_playlist_is_kept() {
        for (name, kept) in [
            (Some("Une \u{202e}liste"), Some("Une liste")),
            (Some("\u{202e}\u{200b}"), None),
            (None, None),
        ] {
            let whole = Gathered::default().add(part(name, 1, 1, true));
            let Some(Progress::Whole(listing)) = whole else {
                panic!("{whole:?}")
            };
            assert_eq!(listing.title.as_ref().map(PreviewTitle::as_str), kept);
        }
    }
}
