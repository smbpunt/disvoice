//! Actions of the admin menu (F40), those of a tab in its own module: the
//! "Storage", "GIF", "Link previews" and "Theme" tabs have their own intents.
//! Voice moderation of a participant too (F108, F110, F111).

use disvoice_protocol::{ChannelId, ImpactId, ServerMute, UserId};

use super::SelectId;

mod channels;
mod members;
mod roles;
mod see_as;
mod server;

pub use channels::{AdminChannelIntent, AdminTarget, Arrow, PlaceSpot, SettingsPane};
pub use members::{AdminMemberIntent, BanChoice, MemberList, ShownMembers};
pub use roles::{AdminRoleIntent, RoleSpot};
pub use see_as::AdminSeeAsIntent;
pub use server::{AdminServerIntent, VideoLimit};

/// Tab of the admin menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdminTab {
    /// Categories and channels (F13, F26).
    Channels,
    /// Roles: their order, their parents and their rights (F592 to F595).
    Roles,
    /// Members: their roles, kick, ban (F41, F616).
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

impl AdminTab {
    /// Every tab, in the order of the column.
    pub const ALL: [AdminTab; 8] = [
        AdminTab::Channels,
        AdminTab::Roles,
        AdminTab::Members,
        AdminTab::Server,
        AdminTab::Gifs,
        AdminTab::Storage,
        AdminTab::LinkPreviews,
        AdminTab::Theme,
    ];
}

/// Action of the admin menu, for whoever its tab is open to (F601); the server
/// remains the sole judge of rights.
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
    /// "Yes" to the question asked over the page, for what it showed (F596,
    /// F609, F614).
    Agree(ImpactId),
    /// "Channels" tab.
    Channels(AdminChannelIntent),
    /// "Roles" tab.
    Roles(AdminRoleIntent),
    /// "Members" tab.
    Members(AdminMemberIntent),
    /// « Voir comme », over the list of a tab (F610).
    SeeAs(AdminSeeAsIntent),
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
