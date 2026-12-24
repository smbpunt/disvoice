//! "Hidden by a full screen" (F465), pure: the two candidate rules, fed by
//! facts read from the system. To be copied by T177.

/// What the system says of one window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    /// Screen that holds the window (any stable number).
    pub screen: u64,
    pub fullscreen: bool,
    pub minimized: bool,
    /// macOS: `occlusionState` contains `Visible`.
    pub visible: bool,
    /// Rank of its last activation: the higher, the later. 0: never.
    pub activated: u64,
}

/// macOS rule: a full screen of ours exists and is itself visible, the
/// window is not, and it is on the same screen (or the screens share their
/// spaces).
pub fn hidden_by_occlusion(all: &[Facts], index: usize, separate_spaces: bool) -> bool {
    let window = all[index];
    !window.visible
        && !window.minimized
        && !window.fullscreen
        && all.iter().enumerate().any(|(other, full)| {
            other != index
                && full.fullscreen
                && full.visible
                && (full.screen == window.screen || !separate_spaces)
        })
}

/// Windows rule (and fallback of macOS): a full screen of ours on the same
/// screen was activated after the window.
pub fn hidden_by_activation(all: &[Facts], index: usize) -> bool {
    let window = all[index];
    !window.minimized
        && all.iter().enumerate().any(|(other, full)| {
            other != index
                && full.fullscreen
                && !full.minimized
                && full.screen == window.screen
                && full.activated > window.activated
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(screen: u64, visible: bool, activated: u64) -> Facts {
        Facts {
            screen,
            fullscreen: false,
            minimized: false,
            visible,
            activated,
        }
    }

    fn full(screen: u64, visible: bool, activated: u64) -> Facts {
        Facts {
            fullscreen: true,
            ..window(screen, visible, activated)
        }
    }

    #[test]
    fn a_full_screen_over_the_window_hides_it() {
        let all = [window(1, false, 1), full(1, true, 2)];
        assert!(hidden_by_occlusion(&all, 0, true));
        assert!(hidden_by_activation(&all, 0));
        assert!(!hidden_by_occlusion(&all, 1, true));
    }

    #[test]
    fn a_full_screen_on_another_screen_hides_nothing() {
        let all = [window(1, true, 1), full(2, true, 2)];
        assert!(!hidden_by_occlusion(&all, 0, true));
        assert!(!hidden_by_activation(&all, 0));
    }

    #[test]
    fn back_to_the_window_without_leaving_the_full_screen() {
        let all = [window(1, true, 3), full(1, false, 2)];
        assert!(!hidden_by_occlusion(&all, 0, true));
        assert!(!hidden_by_activation(&all, 0));
    }

    /// Back on the desktop, another application covers the window: the full
    /// screen sits in another space, nothing is cut (F465).
    #[test]
    fn covered_by_another_application_is_not_hidden() {
        let all = [window(1, false, 3), full(1, false, 2)];
        assert!(!hidden_by_occlusion(&all, 0, true));
        assert!(!hidden_by_activation(&all, 0));
    }

    /// Shared spaces: a full screen on screen 2 blanks screen 1 as well.
    #[test]
    fn shared_spaces_hide_every_screen() {
        let all = [window(1, false, 1), full(2, true, 2)];
        assert!(hidden_by_occlusion(&all, 0, false));
        assert!(!hidden_by_occlusion(&all, 0, true));
    }

    #[test]
    fn two_full_screens_in_two_spaces_of_one_screen() {
        let all = [full(1, false, 2), full(1, true, 3), window(1, false, 1)];
        assert!(hidden_by_occlusion(&all, 2, true));
        // A full screen in a space that is not shown is covered by the other.
        assert!(!hidden_by_occlusion(&all, 0, true));
        assert!(hidden_by_activation(&all, 0));
    }
}
