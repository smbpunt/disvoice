//! Actions of a member's card (F306 to F311): opening near the click, a
//! link behind its warning (F295), "Edit my profile" and the admin
//! actions (F283, F296, F302, F310). The server remains the sole judge of
//! rights; the voice moderation keeps [`super::Moderation`].

use disvoice_protocol::{ProfileLink, Role, UserId};

use super::admin::BanChoice;
use crate::servers::ServerId;

/// Member a click opens the card of, on the server where they are shown
/// (F308): given by the views, never put together by the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CardTarget {
    pub(crate) server: ServerId,
    pub(crate) user: UserId,
}

impl CardTarget {
    pub(crate) fn new(server: ServerId, user: UserId) -> Self {
        Self { server, user }
    }

    /// Target on a server of no launch, for the interface's own tests,
    /// which cannot name a server.
    #[cfg(feature = "test-support")]
    pub fn for_interface_tests(user: UserId) -> Self {
        Self::new(ServerId(0), user)
    }
}

/// Where a card is asked for: the click point and the size of the
/// window, in whole points of the window, from its top left corner. The
/// card is placed from it ([`crate::app::view::MemberCardView`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CardAnchor {
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl CardAnchor {
    /// Click at (`x`, `y`) in a window of `width` × `height` points; a
    /// point beyond the window is brought back to its edge.
    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x: x.min(width),
            y: y.min(height),
            width,
            height,
        }
    }
}

/// Action on the open card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberCardIntent {
    /// Click on a member, on the displayed server or on the home: opens
    /// their card near the click and closes the open one (F306, F308).
    Open(CardTarget, CardAnchor),
    /// The cross of the card.
    Close,
    /// Click on this link: the warning comes first (F295).
    AskLink(ProfileLink),
    /// "Open" of the warning: the interface has handed the address to the
    /// system browser; the warning closes.
    LinkOpened,
    /// "Cancel" of the step in progress: link warning, rename, kick, ban.
    Back,
    /// "Edit my profile", on my own card (F310).
    EditMine,
    /// "Send a direct message", on another's card (F378): shows our
    /// conversation, opened or created.
    SendDirect,
    /// Shows the nickname input of an admin (F283).
    StartRename,
    /// Sends the nickname typed in [`super::Field::MemberNickname`].
    ConfirmRename,
    /// Asks to confirm the kick (F310).
    Kick,
    /// Confirms the kick.
    ConfirmKick,
    /// Shows the ban durations.
    StartBan,
    /// Chooses this duration, to confirm; [`BanChoice::Custom`] is not
    /// offered here.
    Ban(BanChoice),
    /// Confirms the ban for the chosen duration.
    ConfirmBan,
    /// Gives this role to the member.
    SetRole(Role),
    /// Clears the member's tagline (F296).
    ClearTagline,
    /// Removes this link of the member (F296); nothing leaves if it is no
    /// longer in their profile.
    RemoveLink(ProfileLink),
    /// Asks « Retirer la photo ? » before removing the member's picture
    /// (F302, F377).
    RemoveAvatar,
    /// « Retirer » of the question: removes the member's picture.
    ConfirmRemoveAvatar,
}
