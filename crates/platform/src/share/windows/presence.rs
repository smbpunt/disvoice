//! Is a shared window still there for the one who shares it (pure rule, F555)?
//! The system says that a window closed, not that an application only hid it:
//! many do so, to go on in the notification area or before they end. A window
//! hidden for [`HIDDEN_FOR`] is therefore over too. Minimised, moved, resized,
//! covered or on another virtual desktop, it is still shown for the system.

use std::time::Duration;

/// Time between two looks at the window.
pub(super) const LOOK_EVERY: Duration = Duration::from_millis(250);

/// How long a window stays hidden before it is over. An application that hides
/// its window to show it again at once, on its way to full screen for example,
/// is left alone.
pub(super) const HIDDEN_FOR: Duration = Duration::from_secs(1);

/// What a look at the window says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Look {
    Shown,
    Hidden,
    /// The application no longer answers. The system may then show a picture of
    /// the window in its place: hidden or not, it has not closed.
    Frozen,
}

impl Look {
    pub(super) fn new(visible: bool, frozen: bool) -> Self {
        match (visible, frozen) {
            (_, true) => Self::Frozen,
            (true, false) => Self::Shown,
            (false, false) => Self::Hidden,
        }
    }
}

/// Looks at a window, one after the other.
#[derive(Debug, Default)]
pub(super) struct Presence {
    hidden_since: Option<Duration>,
}

impl Presence {
    /// The window is `look` at instant `at`: is it over?
    pub(super) fn is_over(&mut self, look: Look, at: Duration) -> bool {
        match look {
            Look::Shown | Look::Frozen => {
                self.hidden_since = None;
                false
            }
            Look::Hidden => {
                let since = *self.hidden_since.get_or_insert(at);
                at.saturating_sub(since) >= HIDDEN_FOR
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The instant when a window seen like this, one look after the other, is
    /// over.
    fn over_after(looks: impl IntoIterator<Item = Look>) -> Option<Duration> {
        let mut presence = Presence::default();
        let mut at = Duration::ZERO;
        looks.into_iter().find_map(|look| {
            at += LOOK_EVERY;
            presence.is_over(look, at).then_some(at)
        })
    }

    /// F555: at most two seconds for everyone, the way through the server
    /// included.
    #[test]
    fn a_window_that_stays_hidden_is_over_within_two_seconds() {
        let over = over_after([Look::Hidden; 20]).expect("over");
        assert!(over >= HIDDEN_FOR && over < Duration::from_millis(1_500));
    }

    #[test]
    fn a_window_hidden_for_a_moment_is_not_over() {
        let blink = [Look::Hidden, Look::Hidden, Look::Hidden, Look::Shown];
        assert_eq!(over_after(blink.into_iter().cycle().take(40)), None);
        assert_eq!(over_after([Look::Shown; 40]), None);
    }

    #[test]
    fn a_frozen_window_is_never_over() {
        for visible in [true, false] {
            assert_eq!(over_after([Look::new(visible, true); 40]), None);
        }
        assert_eq!(Look::new(true, false), Look::Shown);
        assert_eq!(Look::new(false, false), Look::Hidden);
    }
}
