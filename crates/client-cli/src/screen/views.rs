//! What a synthetic viewer receives on one slot, judged against the view it
//! asked for (F461, F465, F468). Pure logic.

use std::time::{Duration, Instant};

use disvoice_protocol::{VideoVersion, VideoView, ViewMark, ViewVersion};

use crate::synthetic::PictureHeader;

/// Interval between two keyframe requests, as in the Disvoice client.
const REQUEST_INTERVAL: Duration = Duration::from_millis(500);

/// Without a picture for this long at the end, a view stopped on the way.
const FROZEN: Duration = Duration::from_millis(1_500);

/// Result of a view.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ViewReport {
    /// Between the request and the first picture, in whichever version the
    /// server serves (F487).
    pub(crate) first: Option<Duration>,
    /// Between each change of version, or resumption, and its first picture.
    pub(crate) changes: Vec<Duration>,
    /// Changes of version that brought no picture.
    pub(crate) unanswered: u64,
    /// Times a version did not start with a keyframe.
    pub(crate) starts_without_keyframe: u64,
    /// Pictures had come, then no more until the end.
    pub(crate) frozen: bool,
    /// Pictures received.
    pub(crate) frames: u64,
    /// Pictures missing according to their numbers.
    pub(crate) lost: u64,
    /// Keyframes received besides the one that starts each version.
    pub(crate) extra_keyframes: u64,
    /// Pictures of another video, or without the mark of the view.
    pub(crate) misplaced: u64,
    /// Picture delivery delays (same clock), in microseconds.
    pub(crate) delays_us: Vec<u64>,
}

/// Picture received.
#[derive(Debug, Clone, Copy)]
pub(super) struct Arrival {
    pub(super) picture: PictureHeader,
    pub(super) keyframe: bool,
    pub(super) mark: Option<ViewMark>,
    pub(super) at: Instant,
    /// Same instant, wall clock.
    pub(super) at_us: u64,
}

/// Pictures of one version, one after the other.
#[derive(Debug, Clone, Copy)]
struct Run {
    version: VideoVersion,
    last: u64,
    decodable: bool,
}

/// A view and its counts.
#[derive(Debug)]
pub(super) struct ViewTally {
    view: VideoView,
    /// Version awaited, and since when.
    awaited: Option<(VideoVersion, Instant)>,
    run: Option<Run>,
    asked_at: Option<Instant>,
    /// Last picture that could be shown, or last change of version.
    alive_at: Instant,
    report: ViewReport,
}

/// Version whose pictures are expected; `None` for a paused view.
fn pictures_of(version: ViewVersion) -> Option<VideoVersion> {
    match version {
        ViewVersion::Full => Some(VideoVersion::Full),
        ViewVersion::Light => Some(VideoVersion::Light),
        ViewVersion::Paused => None,
    }
}

impl ViewTally {
    /// View asked for at `now`.
    pub(super) fn new(view: VideoView, now: Instant) -> Self {
        Self {
            view,
            awaited: pictures_of(view.version).map(|version| (version, now)),
            run: None,
            asked_at: None,
            alive_at: now,
            report: ViewReport::default(),
        }
    }

    /// The same video is asked for like this from `now` on.
    pub(super) fn change(&mut self, view: VideoView, now: Instant) {
        if view.version != self.view.version {
            self.report.unanswered += u64::from(self.awaited.is_some());
            self.awaited = pictures_of(view.version).map(|version| (version, now));
            self.alive_at = now;
        }
        if view.version == ViewVersion::Paused {
            self.run = None;
        }
        self.view = view;
    }

    /// Counts a picture; `true` if a keyframe is to be asked for.
    pub(super) fn record(&mut self, arrival: &Arrival) -> bool {
        let PictureHeader {
            header,
            kind,
            version,
        } = arrival.picture;
        let video = (self.view.user_id.get(), self.view.kind);
        if (header.sender, kind) != video || arrival.mark != Some(self.view.mark) {
            self.report.misplaced += 1;
            return false;
        }
        if self.view.version == ViewVersion::Paused {
            // Was on its way.
            return false;
        }
        let run = self.follow(version, header.sequence, arrival.keyframe);
        self.run = Some(run);
        self.report.frames += 1;
        self.report
            .delays_us
            .push(arrival.at_us.saturating_sub(header.sent_at_us));
        if run.decodable {
            self.seen(version, arrival.at);
            return false;
        }
        let quiet = |at: Instant| arrival.at.saturating_duration_since(at) >= REQUEST_INTERVAL;
        let asks = self.asked_at.is_none_or(quiet);
        if asks {
            self.asked_at = Some(arrival.at);
        }
        asks
    }

    /// The pictures received so far, this one included.
    fn follow(&mut self, version: VideoVersion, sequence: u64, keyframe: bool) -> Run {
        let previous = self.run.filter(|run| run.version == version);
        let decodable = match previous {
            Some(run) => {
                let missing = sequence.saturating_sub(run.last + 1);
                self.report.lost += missing;
                self.report.extra_keyframes += u64::from(keyframe);
                keyframe || (run.decodable && missing == 0)
            }
            None => {
                self.report.starts_without_keyframe += u64::from(!keyframe);
                keyframe
            }
        };
        Run {
            version,
            last: sequence,
            decodable,
        }
    }

    /// A picture of `version` could be shown at `now`.
    fn seen(&mut self, version: VideoVersion, now: Instant) {
        self.alive_at = now;
        let first = self.report.first.is_none();
        let answers = |awaited: &mut (VideoVersion, _)| first || awaited.0 == version;
        let Some((_, since)) = self.awaited.take_if(answers) else {
            return;
        };
        let waited = now.saturating_duration_since(since);
        if first {
            self.report.first = Some(waited);
        } else {
            self.report.changes.push(waited);
        }
    }

    /// Result, at the end.
    pub(super) fn finish(mut self, now: Instant) -> ViewReport {
        let shown = self.report.first.is_some();
        self.report.unanswered += u64::from(shown && self.awaited.is_some());
        let silent = now.saturating_duration_since(self.alive_at) > FROZEN;
        self.report.frozen = shown && silent && self.view.version != ViewVersion::Paused;
        self.report
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{UserId, VideoKind, VideoSlot, ViewAudio};

    use super::*;
    use crate::synthetic::Header;

    const FULL: VideoVersion = VideoVersion::Full;
    const LIGHT: VideoVersion = VideoVersion::Light;

    fn view(version: ViewVersion) -> VideoView {
        VideoView {
            slot: VideoSlot::new(3).unwrap(),
            mark: ViewMark(1),
            user_id: UserId::new(9).unwrap(),
            kind: VideoKind::Webcam,
            version,
            audio: ViewAudio::Off,
        }
    }

    /// Picture of the video of [`view`], this long after `start`.
    fn picture(
        start: Instant,
        ms: u64,
        version: VideoVersion,
        sequence: u64,
        keyframe: bool,
    ) -> Arrival {
        let header = Header {
            sender: 9,
            sequence,
            sent_at_us: 1_000,
        };
        Arrival {
            picture: PictureHeader {
                header,
                kind: VideoKind::Webcam,
                version,
            },
            keyframe,
            mark: Some(ViewMark(1)),
            at: start + Duration::from_millis(ms),
            at_us: 3_000,
        }
    }

    #[test]
    fn a_view_counts_its_losses_and_asks_for_a_keyframe() {
        let start = Instant::now();
        let mut tally = ViewTally::new(view(ViewVersion::Full), start);
        assert!(!tally.record(&picture(start, 400, FULL, 10, true)));
        assert!(!tally.record(&picture(start, 433, FULL, 11, false)));
        // Two missing: nothing can be decoded until the next keyframe.
        assert!(tally.record(&picture(start, 533, FULL, 14, false)));
        assert!(!tally.record(&picture(start, 566, FULL, 15, false)));
        assert!(tally.record(&picture(start, 1_100, FULL, 16, false)));
        assert!(!tally.record(&picture(start, 1_133, FULL, 17, true)));
        let report = tally.finish(start + Duration::from_millis(2_000));
        assert!(!report.frozen);
        assert_eq!(report.first, Some(Duration::from_millis(400)));
        assert_eq!((report.frames, report.lost), (6, 2));
        assert_eq!(report.extra_keyframes, 1);
        assert_eq!(report.starts_without_keyframe, 0);
        assert_eq!(report.delays_us, [2_000; 6]);
    }

    /// The time of a change runs until the first picture of the new version;
    /// the numbers of one version say nothing of those of the other.
    #[test]
    fn a_change_of_version_lasts_until_its_first_picture() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut tally = ViewTally::new(view(ViewVersion::Full), start);
        tally.record(&picture(start, 100, FULL, 0, true));
        tally.change(view(ViewVersion::Light), at(1_000));
        tally.record(&picture(start, 1_050, FULL, 1, false));
        tally.record(&picture(start, 1_200, LIGHT, 70, true));
        tally.change(view(ViewVersion::Paused), at(2_000));
        tally.record(&picture(start, 2_010, LIGHT, 71, false));
        tally.change(view(ViewVersion::Full), at(3_000));
        tally.record(&picture(start, 3_300, FULL, 80, true));
        // Never answered.
        tally.change(view(ViewVersion::Light), at(4_000));
        let report = tally.finish(at(4_500));
        let waits = [Duration::from_millis(200), Duration::from_millis(300)];
        assert_eq!(report.changes, waits);
        assert_eq!((report.frames, report.lost), (4, 0));
        assert_eq!((report.unanswered, report.extra_keyframes), (1, 0));
    }

    /// F487: found slow before its first picture, a view starts light.
    #[test]
    fn a_view_lowered_at_once_has_its_first_picture() {
        let start = Instant::now();
        let mut tally = ViewTally::new(view(ViewVersion::Full), start);
        tally.record(&picture(start, 200, LIGHT, 0, true));
        tally.record(&picture(start, 900, FULL, 9, true));
        let report = tally.finish(start + Duration::from_secs(1));
        assert_eq!(report.first, Some(Duration::from_millis(200)));
        assert_eq!((report.changes.len(), report.unanswered), (0, 0));
    }

    #[test]
    fn a_view_that_stops_on_the_way_is_frozen_unless_paused() {
        let start = Instant::now();
        let end = start + Duration::from_secs(10);
        let shown = || {
            let mut tally = ViewTally::new(view(ViewVersion::Full), start);
            tally.record(&picture(start, 100, FULL, 0, true));
            tally
        };
        assert!(shown().finish(end).frozen);
        let mut paused = shown();
        paused.change(view(ViewVersion::Paused), start + Duration::from_secs(1));
        assert!(!paused.finish(end).frozen);
        // Never shown: counted as such, not as frozen.
        let blind = ViewTally::new(view(ViewVersion::Full), start);
        assert!(!blind.finish(end).frozen);
    }

    #[test]
    fn a_picture_of_another_video_or_mark_is_misplaced() {
        let start = Instant::now();
        let mut tally = ViewTally::new(view(ViewVersion::Full), start);
        let good = picture(start, 10, FULL, 0, true);
        let mut other = good;
        other.picture.header.sender = 8;
        let mut share = good;
        share.picture.kind = VideoKind::Share;
        let marked = |mark| Arrival { mark, ..good };
        for wrong in [other, share, marked(None), marked(Some(ViewMark(2)))] {
            assert!(!tally.record(&wrong));
        }
        // Without a keyframe first, a version cannot be shown.
        assert!(tally.record(&picture(start, 20, FULL, 1, false)));
        let report = tally.finish(start);
        assert_eq!((report.misplaced, report.frames), (4, 1));
        assert_eq!((report.starts_without_keyframe, report.first), (1, None));
    }
}
