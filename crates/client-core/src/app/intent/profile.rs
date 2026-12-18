//! Actions on the profile (F278 to F284). No profile page yet (T110):
//! the change of nickname is exercised by the tests; the status is chosen
//! in the menu of my avatar (F284).

use disvoice_protocol::{Status, UserId};

use crate::servers::ServerId;

/// User action on the profile.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ProfileIntent {
    /// Changes the nickname of `user` on `server`: mine, or another's for
    /// an admin (F278, F283); the server judges the rights and the
    /// uniqueness.
    SetNickname {
        /// Server of the profile.
        server: ServerId,
        /// Member renamed.
        user: UserId,
        /// Typed nickname, validated before leaving.
        nickname: String,
    },
    /// Close button of the line "Your nickname on {server} is now
    /// {nickname}." of this server (F283).
    DismissNicknameNote(ServerId),
    /// Click on my avatar of the bottom panel: opens or closes the status
    /// menu (F284).
    ToggleStatusMenu,
    /// Status chosen by hand, for all my servers at once (F284); the menu
    /// closes.
    ChooseStatus(Status),
}
