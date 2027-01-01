//! Actions of the admin menu (F40), those of a tab in its own module: the
//! "Storage", "GIF", "Link previews" and "Theme" tabs have their own intents.
//! Voice moderation of a participant too (F108, F110, F111).

use disvoice_protocol::{ChannelId, ServerMute, UserId};

use super::SelectId;

mod channels;
mod members;
mod roles;
mod server;

pub use channels::{AdminChannelIntent, AdminTarget, Arrow, PlaceSpot};
pub use members::{AdminMemberIntent, BanChoice, MemberList};
pub use roles::{AdminRoleIntent, RoleSpot};
pub use server::{AdminServerIntent, VideoLimit};

/// Tab of the admin menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdminTab {
    /// Categories and channels (F13, F26).
    Channels,
    /// Roles: their order, their parents and their rights (F592 to F595).
    Roles,
    /// Members: kick, ban, promote (F41).
    Members,
    /// Server name and password.
    Server,
    /// GIF library: import, rename, remove, enable (F251, F252).
    Gifs,
    /// Storage, cleanups and quotas (F255 to F259).
    Storage,
    /// Link previews: switch and lists of domains (F398 to F400).
    LinkPreviews,
    /// Theme of the server (F506).
    Theme,
}

/// Action of the admin menu, reserved to admins; the server remains the sole
/// judge of rights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminIntent {
    /// Opens the page for the displayed server.
    Open,
    /// "Back to the server": closes the page at once, whatever is open on it.
    Close,
    /// Changes tab.
    ShowTab(AdminTab),
    /// Unfolds this list of boxes, or folds it.
    Fold(SelectId),
    /// "Channels" tab.
    Channels(AdminChannelIntent),
    /// "Roles" tab.
    Roles(AdminRoleIntent),
    /// "Members" tab.
    Members(AdminMemberIntent),
    /// "Server" tab.
    Server(AdminServerIntent),
}

/// Voice moderation of a participant (F108, F110, F111), offered to
/// admins only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Moderation {
    /// Mutes or restores their microphone (F108).
    ServerMute(UserId, ServerMute),
    /// Moves them to another voice channel (F110).
    Move(UserId, ChannelId),
    /// Removes them from voice; they stay connected (F111).
    RemoveFromVoice(UserId),
}

impl Moderation {
    /// Targeted user.
    pub fn target(self) -> UserId {
        match self {
            Self::ServerMute(user, _) | Self::Move(user, _) | Self::RemoveFromVoice(user) => user,
        }
    }
}
