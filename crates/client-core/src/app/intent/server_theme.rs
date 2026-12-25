//! Actions on the theme of the server (F506), for an admin: the "Theme" tab of
//! the admin menu.

use std::path::PathBuf;

use crate::servers::ServerId;

/// Action on the theme of a server; without a server, that of the open menu.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ServerThemeIntent {
    /// Theme file chosen in the system picker, for this server: the picker may
    /// answer once another one is on screen. It is checked and shown; nothing
    /// is sent.
    Choose(ServerId, PathBuf),
    /// "Give to the server" of the theme shown, or "Try again".
    Send,
    /// "Remove the theme": asks first.
    Remove,
    /// "Remove" of that question.
    ConfirmRemove,
    /// Gives up the question asked, or closes what is said.
    Dismiss,
}
