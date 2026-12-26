//! State of the windows, from the interface to the rule of the videos
//! ([`super::video_plan`]), pure logic. The interface reads the system often
//! and reports only what changed ([`WindowReports`]); the model follows a
//! change once it has lasted ([`FollowedWindows`]).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::intent::VideoIntent;
use crate::desktop::{WindowLook, WindowSeen};
use crate::media::VideoId;

/// Time a change must last before it is followed: that of an animation of the
/// system, during which a window comes and goes.
const SETTLES_IN: Duration = Duration::from_millis(300);

/// A window of Disvoice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowOf {
    /// The main one.
    Main,
    /// The separate window of a video (F154).
    Separate(VideoId),
    /// The one that shows a video in fullscreen (F120).
    Fullscreen(VideoId),
    /// The separate window of the YouTube player (F535).
    PlayerSeparate,
    /// Its fullscreen.
    PlayerFullscreen,
}

impl WindowOf {
    /// Does it only exist to fill a screen?
    fn is_fullscreen(self) -> bool {
        match self {
            Self::Fullscreen(_) | Self::PlayerFullscreen => true,
            Self::Main | Self::Separate(_) | Self::PlayerSeparate => false,
        }
    }
}

/// What the interface last reported of each open window.
#[derive(Debug, Default)]
pub struct WindowReports(HashMap<WindowOf, WindowLook>);

impl WindowReports {
    /// This window has just been closed: told at once, not at the next
    /// reading, or one opened meanwhile for the same video would pass for it.
    pub fn closed(&mut self, window: WindowOf) -> Option<VideoIntent> {
        let known = self.0.remove(&window);
        known.map(|_| VideoIntent::Window(window, None))
    }

    /// The windows open now, as just read: what to tell the model, nothing if
    /// nothing changed. One that is no longer there is told too.
    pub fn changes(&mut self, open: Vec<(WindowOf, WindowLook)>) -> Vec<VideoIntent> {
        let now: HashMap<_, _> = open.into_iter().collect();
        let gone = self.0.keys().filter(|window| !now.contains_key(window));
        let gone = gone.map(|window| VideoIntent::Window(*window, None));
        let changed = now
            .iter()
            .filter(|(window, look)| self.0.get(window) != Some(look))
            .map(|(window, look)| VideoIntent::Window(*window, Some(*look)));
        let changes = gone.chain(changed).collect();
        self.0 = now;
        changes
    }
}

/// A window, and the change that does not last yet.
#[derive(Debug, Clone, Copy, Default)]
struct Followed {
    settled: WindowLook,
    next: Option<(WindowLook, Instant)>,
}

/// State of each window, as the model follows it.
#[derive(Debug, Clone, Default)]
pub(crate) struct FollowedWindows(HashMap<WindowOf, Followed>);

impl FollowedWindows {
    /// What can be seen of a window; on screen as long as nothing is said of
    /// it.
    pub(crate) fn seen(&self, window: WindowOf) -> WindowSeen {
        self.look(window).seen
    }

    /// Same, with what the player also minds (F533).
    pub(crate) fn look(&self, window: WindowOf) -> WindowLook {
        let followed = self.0.get(&window);
        followed.map_or_else(WindowLook::default, |followed| followed.settled)
    }

    /// The interface reports a window, or that it is closed.
    pub(crate) fn report(&mut self, window: WindowOf, look: Option<WindowLook>, now: Instant) {
        let Some(look) = look else {
            self.0.remove(&window);
            return;
        };
        let followed = self.0.entry(window).or_default();
        let since = match followed.next {
            Some((next, since)) if next == look => since,
            Some(_) | None => now,
        };
        followed.next = (look != followed.settled).then_some((look, since));
    }

    /// The fullscreen `left` closes over `window`: what it covered is seen
    /// again at once, without waiting for the system to say so, or the video
    /// that goes back there would be cut for a moment. If the system still
    /// says it is covered, it is so again later. With another fullscreen
    /// open, which may be the one that covers it, the system decides: nothing
    /// hidden is to be heard, even for a moment.
    pub(crate) fn uncover(&mut self, window: WindowOf, left: WindowOf, now: Instant) {
        let mut others = self.0.iter().filter(|(other, _)| **other != left);
        if others.any(|(_, other)| other.settled.fullscreen) {
            return;
        }
        let Some(followed) = self.0.get_mut(&window) else {
            return;
        };
        if followed.settled.seen == WindowSeen::Covered {
            let (next, since) = followed.next.unwrap_or((followed.settled, now));
            followed.settled.seen = WindowSeen::Visible;
            followed.settled.overlapped = false;
            followed.next = (next != followed.settled).then_some((next, since));
        }
    }

    /// This window has just been put away by its close button: followed at
    /// once. What was last said of it comes back if the system goes on saying
    /// it, as when it is opened again before the next reading.
    pub(crate) fn put_away(&mut self, window: WindowOf, now: Instant) {
        let followed = self.0.entry(window).or_default();
        let said = followed.next.map_or(followed.settled, |(next, _)| next);
        followed.settled.seen = WindowSeen::Reduced;
        followed.next = (said != followed.settled).then_some((said, now));
    }

    /// Time left before the next change is to be followed.
    pub(crate) fn settle_in(&self, now: Instant) -> Option<Duration> {
        let waiting = self.0.values().filter_map(|followed| followed.next);
        waiting.map(|(_, since)| left(since, now)).min()
    }

    /// Follows the changes that lasted; the fullscreen windows that stopped
    /// filling their screen without being asked to: the system did it (green
    /// button of macOS).
    pub(crate) fn settle(&mut self, now: Instant) -> Vec<WindowOf> {
        let mut left_by_system = Vec::new();
        for (window, followed) in &mut self.0 {
            let due = |(_, since): &mut (WindowLook, Instant)| left(*since, now).is_zero();
            let Some((look, _)) = followed.next.take_if(due) else {
                continue;
            };
            if window.is_fullscreen() && followed.settled.fullscreen && !look.fullscreen {
                left_by_system.push(*window);
            }
            followed.settled = look;
        }
        left_by_system
    }
}

fn left(since: Instant, now: Instant) -> Duration {
    SETTLES_IN.saturating_sub(now.saturating_duration_since(since))
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{UserId, VideoKind};

    use super::*;

    const MAIN: WindowOf = WindowOf::Main;
    const COVERED: WindowLook = look(WindowSeen::Covered, false);
    const VISIBLE: WindowLook = look(WindowSeen::Visible, false);
    const FULL: WindowLook = look(WindowSeen::Visible, true);

    const fn look(seen: WindowSeen, fullscreen: bool) -> WindowLook {
        WindowLook {
            seen,
            fullscreen,
            overlapped: false,
        }
    }

    fn millis(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    fn share() -> VideoId {
        VideoId::share(UserId::new(1).unwrap())
    }

    fn webcam() -> VideoId {
        VideoId {
            kind: VideoKind::Webcam,
            ..share()
        }
    }

    /// Only what changed is told, a closed window included.
    #[test]
    fn only_changes_are_reported() {
        let mut reports = WindowReports::default();
        let full = WindowOf::Fullscreen(share());
        let first = reports.changes(vec![(MAIN, VISIBLE)]);
        assert_eq!(first, [VideoIntent::Window(MAIN, Some(VISIBLE))]);
        assert_eq!(reports.changes(vec![(MAIN, VISIBLE)]), []);
        let opened = reports.changes(vec![(MAIN, VISIBLE), (full, FULL)]);
        assert_eq!(opened, [VideoIntent::Window(full, Some(FULL))]);
        let closed = reports.changes(vec![(MAIN, VISIBLE)]);
        assert_eq!(closed, [VideoIntent::Window(full, None)]);
        // Closed then opened again between two readings: told both times.
        reports.changes(vec![(MAIN, VISIBLE), (full, FULL)]);
        assert_eq!(reports.closed(full), Some(VideoIntent::Window(full, None)));
        assert_eq!(reports.closed(full), None);
        let again = reports.changes(vec![(MAIN, VISIBLE), (full, FULL)]);
        assert_eq!(again, [VideoIntent::Window(full, Some(FULL))]);
    }

    /// A change is followed after 300 ms, counted from its first report; one
    /// that does not last never is.
    #[test]
    fn a_change_is_followed_once_it_lasts() {
        let start = Instant::now();
        let mut windows = FollowedWindows::default();
        assert_eq!(windows.settle_in(start), None);
        windows.report(MAIN, Some(COVERED), start);
        windows.report(MAIN, Some(COVERED), start + millis(200));
        assert_eq!(windows.settle_in(start + millis(200)), Some(millis(100)));
        windows.settle(start + millis(299));
        assert_eq!(windows.seen(MAIN), WindowSeen::Visible);
        windows.settle(start + millis(300));
        assert_eq!(windows.seen(MAIN), WindowSeen::Covered);
        assert_eq!(windows.settle_in(start + millis(300)), None);
        windows.report(MAIN, Some(VISIBLE), start + millis(400));
        windows.report(MAIN, Some(COVERED), start + millis(500));
        windows.settle(start + millis(900));
        assert_eq!(windows.seen(MAIN), WindowSeen::Covered);
    }

    /// The end of a fullscreen uncovers at once; what the system goes on
    /// saying comes back.
    #[test]
    fn the_end_of_a_fullscreen_does_not_wait() {
        let left = WindowOf::Fullscreen(share());
        let start = Instant::now();
        let mut windows = FollowedWindows::default();
        windows.report(MAIN, Some(COVERED), start);
        windows.settle(start + millis(300));
        let mut others = windows.clone();
        others.report(WindowOf::Fullscreen(webcam()), Some(FULL), start);
        others.settle(start + millis(400));
        others.uncover(MAIN, left, start + millis(400));
        assert_eq!(others.seen(MAIN), WindowSeen::Covered, "maybe by the other");
        windows.uncover(MAIN, left, start + millis(400));
        assert_eq!(windows.seen(MAIN), WindowSeen::Visible);
        let mut still = windows.clone();
        still.settle(start + millis(700));
        assert_eq!(still.seen(MAIN), WindowSeen::Covered);
        windows.report(MAIN, Some(VISIBLE), start + millis(500));
        assert_eq!(windows.settle_in(start + millis(500)), None);
        windows.settle(start + millis(900));
        assert_eq!(windows.seen(MAIN), WindowSeen::Visible);
        // A reduced window stays so.
        windows.report(MAIN, Some(look(WindowSeen::Reduced, false)), start);
        windows.settle(start + millis(1_000));
        windows.uncover(MAIN, left, start + millis(1_000));
        assert_eq!(windows.seen(MAIN), WindowSeen::Reduced);
    }

    /// The fullscreen left by the system is given once; not the one that has
    /// not filled its screen yet, nor another window.
    #[test]
    fn the_fullscreen_left_by_the_system_is_told() {
        let start = Instant::now();
        let mut windows = FollowedWindows::default();
        let fulls = [WindowOf::Fullscreen(share()), WindowOf::PlayerFullscreen];
        let others = [WindowOf::Separate(share()), WindowOf::PlayerSeparate, MAIN];
        let steps = [
            (VISIBLE, false),
            (COVERED, false),
            (FULL, false),
            (VISIBLE, true),
        ];
        for (step, (look, told)) in steps.into_iter().enumerate() {
            let at = start + millis(1_000) * u32::try_from(step).unwrap();
            for window in fulls.into_iter().chain(others) {
                windows.report(window, Some(look), at);
            }
            let left = windows.settle(at + millis(300));
            assert_eq!(left.len(), if told { 2 } else { 0 });
            assert!(left.iter().all(|window| fulls.contains(window)));
        }
    }

    /// F533: the main window put away is so at once; opened again before the
    /// system said anything, it is back a moment later.
    #[test]
    fn a_window_put_away_is_followed_at_once() {
        let start = Instant::now();
        let mut windows = FollowedWindows::default();
        windows.report(MAIN, Some(VISIBLE), start);
        windows.put_away(MAIN, start);
        assert_eq!(windows.seen(MAIN), WindowSeen::Reduced);
        let mut confirmed = windows.clone();
        let reduced = look(WindowSeen::Reduced, false);
        confirmed.report(MAIN, Some(reduced), start + millis(100));
        assert_eq!(confirmed.settle_in(start + millis(100)), None);
        assert_eq!(confirmed.seen(MAIN), WindowSeen::Reduced);
        windows.settle(start + millis(300));
        assert_eq!(windows.seen(MAIN), WindowSeen::Visible);
    }
}
