//! What can be seen of the windows of Disvoice (F465, F467), pure logic:
//! `disvoice-platform` reads the facts of each window from the system
//! ([`WindowFacts`]), [`look`] says which ones a fullscreen of Disvoice
//! covers. What is then received of a video is not decided here.

/// What can be seen of a window of Disvoice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WindowSeen {
    /// On screen, even behind another application (F465).
    #[default]
    Visible,
    /// Minimized, or hidden in the notification area (F467).
    Reduced,
    /// Behind a fullscreen of Disvoice other than its own (F465).
    Covered,
}

/// Where the system says a window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowPresence {
    /// Minimized or hidden: on no screen until it is brought back.
    Reduced,
    /// Part of it is on screen, as far as the system says.
    InSight,
    /// The system shows nothing of it: behind other windows, or in another
    /// space (macOS); on another virtual desktop (Windows).
    OutOfSight,
}

/// What the system says of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowFacts {
    /// Where it is.
    pub presence: WindowPresence,
    /// Does it fill its screen, whoever asked for it (a button of Disvoice or
    /// of the system)?
    pub fullscreen: bool,
    /// Its screen, if the system knows it.
    pub screen: Option<u64>,
    /// Rank in the stack of the windows, 0 in front, on a system that does not
    /// say what is behind another window (Windows): each activation brings a
    /// window in front. `None` where [`WindowPresence`] says it (macOS).
    pub depth: Option<usize>,
    /// Where it is among all the windows; `None`, the system does not say.
    pub area: Option<WindowArea>,
}

/// Rectangle of a window over all the screens, in the unit of the system, and
/// its rank among the windows of Disvoice at least, 0 in front.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowArea {
    /// 0 in front.
    pub rank: usize,
    /// Left edge.
    pub left: i32,
    /// Edge at one end of the vertical axis, whichever way it goes.
    pub start: i32,
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
}

/// Two windows side by side may share a few points of their edges: that much
/// hides nothing.
const SLIVER: i32 = 8;

impl WindowArea {
    /// Do the two have more than their edges in common?
    fn meets(self, other: Self) -> bool {
        let common = |start: i32, length: i32, other: i32, other_length: i32| {
            let end = start.saturating_add(length);
            let other_end = other.saturating_add(other_length);
            end.min(other_end).saturating_sub(start.max(other)) > SLIVER
        };
        common(self.left, self.width, other.left, other.width)
            && common(self.start, self.height, other.start, other.height)
    }
}

/// Does a fullscreen leave the other screens alone?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScreenSpaces {
    /// Yes: Windows, and macOS unless told otherwise.
    Separate,
    /// No: macOS without "Displays have separate Spaces", where a fullscreen
    /// takes them all.
    Shared,
}

/// A window, as Disvoice follows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct WindowLook {
    /// What can be seen of it.
    pub seen: WindowSeen,
    /// Does it fill its screen?
    pub fullscreen: bool,
    /// Is another window of Disvoice in front of a part of it? Only the
    /// YouTube player minds (F533).
    pub overlapped: bool,
}

/// What can be seen of each window of Disvoice, in the order of `windows`,
/// which are all of them.
pub fn look(windows: &[WindowFacts], spaces: ScreenSpaces) -> Vec<WindowLook> {
    let seen = |index: usize, window: &WindowFacts| {
        let mut others = windows
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index);
        if window.presence == WindowPresence::Reduced {
            WindowSeen::Reduced
        } else if others.any(|(_, other)| covers(other, window, spaces)) {
            WindowSeen::Covered
        } else {
            WindowSeen::Visible
        }
    };
    let overlapped = |index: usize, window: &WindowFacts| {
        let mut others = windows.iter().enumerate();
        others.any(|(other, facts)| other != index && overlaps(facts, window))
    };
    windows
        .iter()
        .enumerate()
        .map(|(index, window)| WindowLook {
            seen: seen(index, window),
            fullscreen: window.fullscreen,
            overlapped: overlapped(index, window),
        })
        .collect()
}

/// Is `under` hidden by the fullscreen `over`? Only if that one is itself on
/// screen: otherwise something else hides `under`, such as another
/// application once back on the desktop. Being on the same screen is not
/// enough: Disvoice may have been brought back without leaving the
/// fullscreen. A screen the system does not know covers nothing.
fn covers(over: &WindowFacts, under: &WindowFacts, spaces: ScreenSpaces) -> bool {
    let reaches = match spaces {
        ScreenSpaces::Shared => true,
        ScreenSpaces::Separate => over.screen.is_some() && over.screen == under.screen,
    };
    let behind = match (over.depth, under.depth) {
        (Some(over), Some(under)) => over < under,
        (None, _) | (_, None) => false,
    };
    let hidden = under.presence == WindowPresence::OutOfSight || behind;
    over.fullscreen && over.presence == WindowPresence::InSight && reaches && hidden
}

/// Is `over`, whatever its size, in front of a part of `under`? Not if it is
/// itself out of sight, behind another application: it is then that one that
/// hides both. Nothing goes behind a fullscreen of macOS, alone in its space:
/// out of sight, it has left its place to what is in sight there.
fn overlaps(over: &WindowFacts, under: &WindowFacts) -> bool {
    let (Some(front), Some(back)) = (over.area, under.area) else {
        return false;
    };
    let left = under.fullscreen && under.presence == WindowPresence::OutOfSight;
    over.presence == WindowPresence::InSight
        && under.presence != WindowPresence::Reduced
        && (front.rank < back.rank || left)
        && front.meets(back)
}

/// Where the mouse is. A window of another application over ours is not told
/// apart: a move in it is one over ours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerSeen {
    /// Over all the screens, in the unit of the system.
    pub on_screens: (f64, f64),
    /// In the window, in points from its top left corner; `None`: out of it.
    pub in_window: Option<(f32, f32)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Option<u64> = Some(1);
    const RIGHT: Option<u64> = Some(2);
    const VISIBLE: WindowSeen = WindowSeen::Visible;
    const COVERED: WindowSeen = WindowSeen::Covered;

    fn mac(presence: WindowPresence, fullscreen: bool, screen: Option<u64>) -> WindowFacts {
        WindowFacts {
            presence,
            fullscreen,
            screen,
            depth: None,
            area: None,
        }
    }

    fn windows(depth: usize, fullscreen: bool, screen: Option<u64>) -> WindowFacts {
        WindowFacts {
            depth: Some(depth),
            ..mac(WindowPresence::InSight, fullscreen, screen)
        }
    }

    fn seen(windows: &[WindowFacts], spaces: ScreenSpaces) -> Vec<WindowSeen> {
        let looks = look(windows, spaces);
        looks.iter().map(|look| look.seen).collect()
    }

    fn apart(windows: &[WindowFacts]) -> Vec<WindowSeen> {
        seen(windows, ScreenSpaces::Separate)
    }

    use WindowPresence::{InSight, OutOfSight, Reduced};

    /// macOS: the fullscreen hides what is on its screen, whichever window of
    /// Disvoice it is, and never itself.
    #[test]
    fn a_fullscreen_covers_its_screen() {
        let full = mac(InSight, true, LEFT);
        let hidden = mac(OutOfSight, false, LEFT);
        assert_eq!(apart(&[hidden, full]), [COVERED, VISIBLE]);
        assert_eq!(apart(&[full, hidden, hidden]), [VISIBLE, COVERED, COVERED]);
        let looks = look(&[hidden, full], ScreenSpaces::Separate);
        assert_eq!((looks[0].fullscreen, looks[1].fullscreen), (false, true));
    }

    /// macOS, two screens: what is on the other one goes on, even behind
    /// another application; not when the screens share their spaces.
    #[test]
    fn the_other_screen_goes_on_unless_the_spaces_are_shared() {
        let full = mac(InSight, true, LEFT);
        let in_sight = mac(InSight, false, RIGHT);
        let behind = mac(OutOfSight, false, RIGHT);
        assert_eq!(apart(&[in_sight, full]), [VISIBLE; 2]);
        assert_eq!(apart(&[behind, full]), [VISIBLE; 2]);
        let shared = |windows: &[WindowFacts]| seen(windows, ScreenSpaces::Shared);
        assert_eq!(shared(&[behind, full]), [COVERED, VISIBLE]);
        assert_eq!(shared(&[in_sight, full]), [VISIBLE; 2]);
        // Two fullscreens on two screens.
        let other = mac(InSight, true, RIGHT);
        assert_eq!(apart(&[full, other, behind]), [VISIBLE, VISIBLE, COVERED]);
    }

    /// macOS: another application over Disvoice covers nothing, without a
    /// fullscreen, or with one left open in another space.
    #[test]
    fn another_application_covers_nothing() {
        let behind = mac(OutOfSight, false, LEFT);
        assert_eq!(apart(&[behind]), [VISIBLE]);
        let elsewhere = mac(OutOfSight, true, LEFT);
        assert_eq!(apart(&[behind, elsewhere]), [VISIBLE; 2]);
        assert_eq!(
            seen(&[behind, elsewhere], ScreenSpaces::Shared),
            [VISIBLE; 2]
        );
    }

    /// macOS: back to Disvoice without leaving the fullscreen: Disvoice goes
    /// on. Two fullscreens on one screen: the one in sight covers the other.
    #[test]
    fn back_to_disvoice_with_the_fullscreen_still_open() {
        let elsewhere = mac(OutOfSight, true, LEFT);
        let main = mac(InSight, false, LEFT);
        assert_eq!(apart(&[main, elsewhere]), [VISIBLE; 2]);
        let full = mac(InSight, true, LEFT);
        assert_eq!(apart(&[elsewhere, full]), [COVERED, VISIBLE]);
        // Side by side in the same space.
        assert_eq!(apart(&[full, full]), [VISIBLE; 2]);
    }

    /// Reduced is not covered, and a reduced fullscreen covers nothing.
    #[test]
    fn a_reduced_window_is_neither_covered_nor_covering() {
        let full = mac(InSight, true, LEFT);
        let reduced = mac(Reduced, false, LEFT);
        assert_eq!(apart(&[reduced, full]), [WindowSeen::Reduced, VISIBLE]);
        let gone = mac(Reduced, true, LEFT);
        let behind = mac(OutOfSight, false, LEFT);
        assert_eq!(apart(&[behind, gone]), [VISIBLE, WindowSeen::Reduced]);
        let gone = WindowFacts {
            presence: Reduced,
            ..windows(0, true, LEFT)
        };
        assert_eq!(apart(&[windows(1, false, LEFT), gone])[0], VISIBLE);
    }

    /// Windows: the fullscreen covers what is under it in the stack, on its
    /// screen only; Alt+Tab brings Disvoice back over it.
    #[test]
    fn on_windows_the_stack_decides() {
        let main = |depth| windows(depth, false, LEFT);
        assert_eq!(
            apart(&[main(3), windows(0, true, LEFT)]),
            [COVERED, VISIBLE]
        );
        assert_eq!(apart(&[main(3), windows(0, true, RIGHT)]), [VISIBLE; 2]);
        // Brought back: over the fullscreen, unlike the other window.
        let all = [main(0), windows(1, true, LEFT), main(2)];
        assert_eq!(apart(&all), [VISIBLE, VISIBLE, COVERED]);
        // Two fullscreens on one screen: the last activated.
        let both = [windows(1, true, LEFT), windows(0, true, LEFT)];
        assert_eq!(apart(&both), [COVERED, VISIBLE]);
    }

    /// Windows: a fullscreen on another virtual desktop covers nothing here;
    /// on this one, it covers what is on another.
    #[test]
    fn on_windows_another_desktop_hides_the_fullscreen() {
        let away = |facts| WindowFacts {
            presence: OutOfSight,
            ..facts
        };
        let main = windows(1, false, LEFT);
        assert_eq!(apart(&[main, away(windows(0, true, LEFT))]), [VISIBLE; 2]);
        let under = [away(windows(0, false, LEFT)), windows(1, true, LEFT)];
        assert_eq!(apart(&under), [COVERED, VISIBLE]);
    }

    /// A screen the system does not know: nothing is cut.
    #[test]
    fn an_unknown_screen_covers_nothing() {
        let full = mac(InSight, true, None);
        let hidden = mac(OutOfSight, false, None);
        assert_eq!(apart(&[hidden, full]), [VISIBLE; 2]);
    }

    fn at(facts: WindowFacts, rank: usize, (left, start): (i32, i32)) -> WindowFacts {
        WindowFacts {
            area: Some(WindowArea {
                rank,
                left,
                start,
                width: 960,
                height: 540,
            }),
            ..facts
        }
    }

    fn overlapped(windows: &[WindowFacts]) -> Vec<bool> {
        let looks = look(windows, ScreenSpaces::Separate);
        looks.iter().map(|look| look.overlapped).collect()
    }

    /// F533: a window of Disvoice in front of a part of another, on any system;
    /// what is seen of it for the shares does not change.
    #[test]
    fn a_window_in_front_overlaps_the_one_behind() {
        for facts in [mac(InSight, false, LEFT), windows(0, false, LEFT)] {
            let pair = [at(facts, 1, (0, 0)), at(facts, 0, (600, 300))];
            assert_eq!(overlapped(&pair), [true, false]);
            assert_eq!(look(&pair, ScreenSpaces::Separate)[1].seen, VISIBLE);
            // Side by side, or with their edges on each other.
            for beside in [(960, 0), (953, 0), (0, 540), (-955, 200), (2000, 0)] {
                let pair = [at(facts, 1, (0, 0)), at(facts, 0, beside)];
                assert_eq!(overlapped(&pair), [false; 2], "{beside:?}");
            }
        }
    }

    /// F533: behind another application, both windows are; and one put away is
    /// in front of nothing.
    #[test]
    fn only_a_window_in_sight_overlaps() {
        let hidden = at(mac(OutOfSight, false, LEFT), 1, (0, 0));
        let front = |presence| at(mac(presence, false, LEFT), 0, (0, 0));
        assert_eq!(overlapped(&[hidden, front(InSight)]), [true, false]);
        for presence in [OutOfSight, Reduced] {
            assert_eq!(overlapped(&[hidden, front(presence)]), [false; 2]);
        }
        let unknown = mac(InSight, false, LEFT);
        assert_eq!(overlapped(&[hidden, unknown]), [false; 2]);
    }

    /// macOS: back on the desktop with a fullscreen left open, whatever the
    /// ranks say across the spaces.
    #[test]
    fn a_fullscreen_left_in_its_space_is_overlapped() {
        let full = |presence| at(mac(presence, true, LEFT), 0, (0, 0));
        let main = at(mac(InSight, false, LEFT), 1, (100, 100));
        assert_eq!(overlapped(&[full(OutOfSight), main]), [true, false]);
        let covered = at(mac(OutOfSight, false, LEFT), 1, (100, 100));
        assert_eq!(overlapped(&[full(InSight), covered]), [false, true]);
        // On the other screen, nothing of it is in front.
        let elsewhere = at(mac(InSight, false, RIGHT), 1, (2000, 100));
        assert_eq!(overlapped(&[full(OutOfSight), elsewhere]), [false; 2]);
    }
}
