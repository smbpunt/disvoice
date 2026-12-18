//! Actions on the profile (F278 to F283). No profile page yet (T110):
//! the change of nickname is exercised by the tests.

use disvoice_protocol::UserId;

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
}
