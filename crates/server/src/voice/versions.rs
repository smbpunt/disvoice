//! Versions of each video its sender is told to encode (F468): pure logic.
//! A version is announced as soon as someone asks for it, and withdrawn once
//! nobody has for `LINGER`: a click there and back does not restart the
//! encoder, and a viewer who changes version keeps the previous one until
//! the key frame of the new one. The sender obeys the last list at once.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use disvoice_protocol::{VideoVersion, WantedVersions};

use super::views::VideoId;

/// Time a version is still sent once nobody asks for it.
pub(crate) const LINGER: Duration = Duration::from_secs(2);

/// What a sender was told of a version.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Told {
    /// Not to be sent.
    #[default]
    Idle,
    /// To be sent.
    Wanted,
    /// To be sent, but nobody asks for it any more: withdrawn at this
    /// instant.
    Until(Instant),
}

impl Told {
    fn follow(self, asked: bool, now: Instant) -> Self {
        match (asked, self) {
            (true, _) => Told::Wanted,
            (false, Told::Wanted) => Told::Until(now + LINGER),
            (false, Told::Until(end)) if end <= now => Told::Idle,
            (false, Told::Until(_) | Told::Idle) => self,
        }
    }

    fn deadline(self) -> Option<Instant> {
        match self {
            Told::Until(end) => Some(end),
            Told::Idle | Told::Wanted => None,
        }
    }
}

/// Versions of a video, and what is said of each.
type Versions = [(VideoVersion, Told); 2];

const NOTHING_TOLD: Versions = [
    (VideoVersion::Full, Told::Idle),
    (VideoVersion::Light, Told::Idle),
];

fn sent(versions: &Versions) -> Vec<VideoVersion> {
    versions
        .iter()
        .filter(|(_, told)| *told != Told::Idle)
        .map(|(version, _)| *version)
        .collect()
}

/// What the senders were told; nothing about a video: it is not to be sent.
#[derive(Debug, Default)]
pub(crate) struct ToldVersions {
    videos: HashMap<VideoId, Versions>,
}

impl ToldVersions {
    /// Looks at who asks for `video` at `now` (`asked`): the new list to
    /// announce to its sender, if it changed.
    pub(crate) fn update(
        &mut self,
        video: VideoId,
        asked: impl Fn(VideoVersion) -> bool,
        now: Instant,
    ) -> Option<WantedVersions> {
        let versions = self.videos.entry(video).or_insert(NOTHING_TOLD);
        let before = sent(versions);
        for (version, told) in versions.iter_mut() {
            *told = told.follow(asked(*version), now);
        }
        let after = sent(versions);
        // At most one of each: the list is always valid.
        (after != before)
            .then(|| WantedVersions::new(after).ok())
            .flatten()
    }

    /// This video stopped.
    pub(crate) fn stopped(&mut self, video: VideoId) {
        self.videos.remove(&video);
    }

    /// Next instant when a version is withdrawn.
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.videos
            .values()
            .flatten()
            .filter_map(|(_, told)| told.deadline())
            .min()
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::UserId;

    use super::*;

    const FULL: VideoVersion = VideoVersion::Full;
    const LIGHT: VideoVersion = VideoVersion::Light;

    fn video() -> VideoId {
        VideoId::share(UserId::new(1).unwrap())
    }

    /// List announced when these versions are asked for at `now`.
    fn update(
        told: &mut ToldVersions,
        asked: &[VideoVersion],
        now: Instant,
    ) -> Option<Vec<VideoVersion>> {
        told.update(video(), |version| asked.contains(&version), now)
            .map(|versions| versions.as_slice().to_vec())
    }

    #[test]
    fn a_version_is_announced_at_once_and_withdrawn_after_a_while() {
        let start = Instant::now();
        let mut told = ToldVersions::default();
        assert_eq!(update(&mut told, &[], start), None, "nothing to say");
        assert_eq!(update(&mut told, &[FULL], start), Some(vec![FULL]));
        assert_eq!(update(&mut told, &[FULL], start), None, "already told");
        assert_eq!(told.next_deadline(), None);
        // The viewer goes to the light version: both, then the light alone.
        let switch = start + Duration::from_secs(1);
        assert_eq!(update(&mut told, &[LIGHT], switch), Some(vec![FULL, LIGHT]));
        let end = switch + LINGER;
        assert_eq!(told.next_deadline(), Some(end));
        let early = end - Duration::from_millis(1);
        assert_eq!(update(&mut told, &[LIGHT], early), None);
        assert_eq!(update(&mut told, &[LIGHT], end), Some(vec![LIGHT]));
        assert_eq!(told.next_deadline(), None);
        // Nobody any more: an empty list, sound included.
        assert_eq!(update(&mut told, &[], end), None);
        assert_eq!(update(&mut told, &[], end + LINGER), Some(vec![]));
    }

    #[test]
    fn a_click_there_and_back_says_nothing() {
        let start = Instant::now();
        let mut told = ToldVersions::default();
        update(&mut told, &[FULL], start);
        assert_eq!(update(&mut told, &[], start), None);
        let back = start + Duration::from_millis(1_900);
        assert_eq!(update(&mut told, &[FULL], back), None);
        assert_eq!(told.next_deadline(), None);
        assert_eq!(update(&mut told, &[FULL], start + LINGER * 2), None);
    }

    /// A share started again starts from nothing told.
    #[test]
    fn a_stopped_video_is_forgotten() {
        let start = Instant::now();
        let mut told = ToldVersions::default();
        update(&mut told, &[FULL], start);
        update(&mut told, &[], start);
        told.stopped(video());
        assert_eq!(told.next_deadline(), None);
        assert_eq!(update(&mut told, &[FULL], start), Some(vec![FULL]));
    }
}
