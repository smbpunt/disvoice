//! Badge of the Dock icon (macOS) or of the taskbar button (Windows,
//! F354): a count of what concerns me, a dot for ordinary unreads,
//! nothing when everything is read.

/// Above this count, the badge says "99+".
const MAX_SHOWN: u64 = 99;

/// What the badge shows (F354).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Badge {
    /// Everything is read.
    Nothing,
    /// Only ordinary unreads.
    Dot,
    /// Personal mentions, replies and private messages unread, at least 1.
    Count(u64),
}

impl Badge {
    /// The badge for `personal` unread messages that concern me (personal
    /// mentions, replies, private messages) and `unread` unreads in all,
    /// across the connected servers.
    pub fn of(personal: u64, unread: u64) -> Self {
        if personal > 0 {
            Self::Count(personal)
        } else if unread > 0 {
            Self::Dot
        } else {
            Self::Nothing
        }
    }

    /// Text of the badge: the count, "99+" above 99, "•" for the dot,
    /// nothing when everything is read.
    pub fn label(self) -> Option<String> {
        match self {
            Self::Nothing => None,
            Self::Dot => Some("•".to_owned()),
            Self::Count(count) if count > MAX_SHOWN => Some(format!("{MAX_SHOWN}+")),
            Self::Count(count) => Some(count.to_string()),
        }
    }

    /// Whether the icon near the clock carries its dot: in the first two
    /// cases of F354, a count or a dot.
    pub fn dot(self) -> bool {
        match self {
            Self::Nothing => false,
            Self::Dot | Self::Count(_) => true,
        }
    }
}

/// The Dock or taskbar badge of this system. No call waits on the system.
pub trait AppBadge: Send {
    /// Shows this badge; called when it changes. On a system without a
    /// badge, nothing happens.
    fn show(&mut self, badge: Badge);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F354: a count, "99+" beyond 99, a dot, nothing.
    #[test]
    fn the_badge_counts_then_dots_then_hides() {
        assert_eq!(Badge::of(3, 10), Badge::Count(3));
        assert_eq!(Badge::of(3, 10).label().as_deref(), Some("3"));
        assert_eq!(Badge::of(99, 99).label().as_deref(), Some("99"));
        assert_eq!(Badge::of(100, 100).label().as_deref(), Some("99+"));
        assert_eq!(Badge::of(0, 4), Badge::Dot);
        assert_eq!(Badge::of(0, 4).label().as_deref(), Some("•"));
        assert_eq!(Badge::of(0, 0), Badge::Nothing);
        assert_eq!(Badge::of(0, 0).label(), None);
    }

    /// F354: the icon near the clock carries a dot in the first two cases.
    #[test]
    fn the_icon_dot_follows_the_badge() {
        assert!(Badge::Count(1).dot());
        assert!(Badge::Count(500).dot());
        assert!(Badge::Dot.dot());
        assert!(!Badge::Nothing.dot());
    }
}
