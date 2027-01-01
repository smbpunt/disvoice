//! Difference between two documents, as unit changes.
//!
//! It serves both ways: file to database (`before` = state of the
//! database, `after` = file) and database to file (`before` = file,
//! `after` = state of the database). An element without an identifier in `before` is
//! a creation not done yet: it is ignored.

use disvoice_protocol::{
    CategoryId, CategoryName, ChannelId, ChannelName, FeatureState, GifLibraryState, Position,
    PriorityAttenuation, ProfileFeatures, PublicKey, Retention, RoleId, RoleName, ServerName,
    StorageLimits, VideoLimits,
};

use super::document::{
    BanEntry, ChannelEntry, ChannelSettings, ConfigDocument, NamedDefaults, NamedOwn, RoleEntry,
    RoleSettings, ServerSettings,
};
use super::{MaxUsers, NetworkConfig};
use crate::link_preview::domains::DomainLists;
use crate::playback::settings::{CompanionKey, PlaybackSettings};
use crate::server_info::DirectFeatures;

mod layout;
mod order;
mod roles;

/// Location of a channel in the target document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Parent {
    /// Outside any category.
    Root,
    /// In a category that has an identifier.
    Category(CategoryId),
    /// In the category created at this position, still without identifier.
    NewCategory(Position),
}

/// A unit change. Positions are those of the target document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Change {
    /// New name of the server.
    RenameServer { from: ServerName, to: ServerName },
    /// New maximum number of users.
    SetMaxUsers { from: MaxUsers, to: MaxUsers },
    /// Change of a role (F618).
    Role(RoleChange),
    /// Settings that every channel follows, modified (F604, F611). A shortened
    /// retention that removes something right away is a deletion for the plan
    /// (F258), here as for a category or a channel.
    SetDefaults {
        from: Box<NamedDefaults>,
        to: Box<NamedDefaults>,
    },
    /// New limits of the videos (F125, F470, F472, F473).
    SetVideoLimits { from: VideoLimits, to: VideoLimits },
    /// New attenuation of the priority speaker (F437).
    SetPriorityAttenuation {
        from: PriorityAttenuation,
        to: PriorityAttenuation,
    },
    /// New maximum size of a file and quotas (F259).
    SetStorageLimits {
        from: StorageLimits,
        to: StorageLimits,
    },
    /// GIF library enabled or disabled (F252).
    SetGifLibrary {
        from: GifLibraryState,
        to: GifLibraryState,
    },
    /// Parts of the profile enabled or disabled (F312): never a deletion,
    /// what is stored is kept.
    SetProfileFeatures {
        from: ProfileFeatures,
        to: ProfileFeatures,
    },
    /// Direct messages or groups enabled or disabled (F340, F367): never a
    /// deletion, the conversations are kept.
    SetDirectFeatures {
        from: DirectFeatures,
        to: DirectFeatures,
    },
    /// New retention of the direct messages (F368). Shortened so that
    /// messages leave right away, it is a deletion for the plan.
    SetDirectKeep { from: Retention, to: Retention },
    /// Picture of the server enabled or disabled (F366, F367): never a
    /// deletion, the picture is kept.
    SetServerPhoto {
        from: FeatureState,
        to: FeatureState,
    },
    /// Link previews enabled or disabled (F399): never a deletion, the
    /// previews are kept.
    SetLinkPreviews {
        from: FeatureState,
        to: FeatureState,
    },
    /// New lists of domains for the link previews (F398): never a deletion,
    /// they apply to the next loads only.
    SetLinkPreviewDomains { from: DomainLists, to: DomainLists },
    /// Music and videos switched on or off (F542): never a deletion, the
    /// rights of the channels are kept.
    SetPlayback {
        from: FeatureState,
        to: FeatureState,
    },
    /// Key of the music program declared, changed or removed (F545).
    SetCompanionKey {
        from: Option<CompanionKey>,
        to: Option<CompanionKey>,
    },
    /// Network modified, applied at restart only (F79).
    SetNetwork(NetworkConfig),
    /// Key added to the admins.
    AddAdmin(PublicKey),
    /// Key removed from the admins.
    RemoveAdmin(PublicKey),
    /// Key banned, or end date changed.
    Ban(BanEntry),
    /// Key unbanned.
    Unban(PublicKey),
    /// Category created; the identifier is known only in the database
    /// to file direction.
    CreateCategory {
        id: Option<CategoryId>,
        name: CategoryName,
        own: NamedOwn,
        position: Position,
    },
    /// Settings of a category modified.
    UpdateCategory {
        id: CategoryId,
        name: CategoryName,
        from: NamedOwn,
        to: NamedOwn,
    },
    /// Category renamed, without loss (F77).
    RenameCategory {
        id: CategoryId,
        from: CategoryName,
        to: CategoryName,
    },
    /// Category moved.
    MoveCategory {
        id: CategoryId,
        name: CategoryName,
        position: Position,
    },
    /// Category deleted (F83).
    DeleteCategory { id: CategoryId, name: CategoryName },
    /// Channel created.
    CreateChannel {
        channel: ChannelEntry,
        parent: Parent,
        position: Position,
    },
    /// Channel renamed, history kept (F77).
    RenameChannel {
        id: ChannelId,
        from: ChannelName,
        to: ChannelName,
    },
    /// Channel moved, within its category or to another.
    MoveChannel {
        id: ChannelId,
        name: ChannelName,
        parent: Parent,
        position: Position,
    },
    /// Type or settings of a modified channel.
    UpdateChannel {
        id: ChannelId,
        name: ChannelName,
        from: ChannelSettings,
        to: ChannelSettings,
    },
    /// Channel deleted with its history (F83).
    DeleteChannel { id: ChannelId, name: ChannelName },
}

/// A change of a role. Its parent is quoted as the target document names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RoleChange {
    /// Role created; the identifier is known only in the database to file
    /// direction.
    Create { role: RoleEntry, position: Position },
    /// Role renamed: the lists that quote it follow.
    Rename {
        id: RoleId,
        from: RoleName,
        to: RoleName,
    },
    /// Color, parent or rights modified.
    Update {
        id: RoleId,
        name: RoleName,
        from: RoleSettings,
        to: RoleSettings,
    },
    /// Role moved, without any effect on the rights (F595).
    Move {
        id: RoleId,
        name: RoleName,
        position: Position,
    },
    /// Role deleted: those who had it lose it (F596).
    Delete { id: RoleId, name: RoleName },
}

impl RoleChange {
    fn is_deletion(&self) -> bool {
        match self {
            Self::Delete { .. } => true,
            Self::Create { .. } | Self::Rename { .. } | Self::Update { .. } | Self::Move { .. } => {
                false
            }
        }
    }
}

impl Change {
    /// Does the change destroy data (channel, category or role)?
    pub(crate) fn is_deletion(&self) -> bool {
        match self {
            Change::DeleteCategory { .. } | Change::DeleteChannel { .. } => true,
            Change::Role(change) => change.is_deletion(),
            Change::RenameServer { .. }
            | Change::SetMaxUsers { .. }
            | Change::SetDefaults { .. }
            | Change::SetVideoLimits { .. }
            | Change::SetPriorityAttenuation { .. }
            | Change::SetStorageLimits { .. }
            | Change::SetGifLibrary { .. }
            | Change::SetProfileFeatures { .. }
            | Change::SetDirectFeatures { .. }
            | Change::SetDirectKeep { .. }
            | Change::SetServerPhoto { .. }
            | Change::SetLinkPreviews { .. }
            | Change::SetLinkPreviewDomains { .. }
            | Change::SetPlayback { .. }
            | Change::SetCompanionKey { .. }
            | Change::SetNetwork(_)
            | Change::AddAdmin(_)
            | Change::RemoveAdmin(_)
            | Change::Ban(_)
            | Change::Unban(_)
            | Change::CreateCategory { .. }
            | Change::UpdateCategory { .. }
            | Change::RenameCategory { .. }
            | Change::MoveCategory { .. }
            | Change::CreateChannel { .. }
            | Change::RenameChannel { .. }
            | Change::MoveChannel { .. }
            | Change::UpdateChannel { .. } => false,
        }
    }
}

/// Changes that lead from `before` to `after`, in an
/// applicable order: settings, roles, admins, bans, creations and
/// modifications, then channel, category and finally role deletions. A role
/// renamed is quoted by its new name on both sides: no list that holds it
/// changed for that. One that goes and leaves its name to another is no longer
/// quoted: a list that holds this name does change.
pub(crate) fn diff(before: &ConfigDocument, after: &ConfigDocument) -> Vec<Change> {
    let taken = roles::taken_names(before.roles(), after.roles());
    let renames = roles::renames(before.roles(), after.roles());
    let before = &before.unquoted(&taken).requoted(&renames);
    let mut changes = settings(before.settings(), after.settings());
    let (roles, deleted_roles) = roles::diff_roles(before.roles(), after.roles());
    changes.extend(roles.into_iter().map(Change::Role));
    if before.defaults() != after.defaults() {
        changes.push(Change::SetDefaults {
            from: Box::new(before.defaults().clone()),
            to: Box::new(after.defaults().clone()),
        });
    }
    if before.preview_domains() != after.preview_domains() {
        changes.push(Change::SetLinkPreviewDomains {
            from: before.preview_domains().clone(),
            to: after.preview_domains().clone(),
        });
    }
    if before.network() != after.network() {
        changes.push(Change::SetNetwork(after.network().clone()));
    }
    changes.extend(admins(before.admins(), after.admins()));
    changes.extend(bans(before.bans(), after.bans()));
    changes.extend(layout::diff_layout(before, after));
    changes.extend(deleted_roles.into_iter().map(Change::Role));
    changes
}

fn settings(before: &ServerSettings, after: &ServerSettings) -> Vec<Change> {
    let mut changes = Vec::new();
    if before.name != after.name {
        changes.push(Change::RenameServer {
            from: before.name.clone(),
            to: after.name.clone(),
        });
    }
    if before.max_users != after.max_users {
        changes.push(Change::SetMaxUsers {
            from: before.max_users,
            to: after.max_users,
        });
    }
    changes.extend(voice(before, after));
    if before.storage != after.storage {
        changes.push(Change::SetStorageLimits {
            from: before.storage,
            to: after.storage,
        });
    }
    changes.extend(features(before, after));
    changes.extend(playback(before.playback, after.playback));
    changes
}

/// Settings of the voice and of the videos: limits, attenuation of the priority speaker.
fn voice(before: &ServerSettings, after: &ServerSettings) -> Vec<Change> {
    let mut changes = Vec::new();
    if before.video != after.video {
        changes.push(Change::SetVideoLimits {
            from: before.video,
            to: after.video,
        });
    }
    if before.priority_attenuation != after.priority_attenuation {
        changes.push(Change::SetPriorityAttenuation {
            from: before.priority_attenuation,
            to: after.priority_attenuation,
        });
    }
    changes
}

/// Parts of the server switched on or off: GIF library, profile, direct
/// messages, picture of the server, link previews.
fn features(before: &ServerSettings, after: &ServerSettings) -> Vec<Change> {
    let mut changes = Vec::new();
    if before.gif_library != after.gif_library {
        changes.push(Change::SetGifLibrary {
            from: before.gif_library,
            to: after.gif_library,
        });
    }
    if before.profile != after.profile {
        changes.push(Change::SetProfileFeatures {
            from: before.profile,
            to: after.profile,
        });
    }
    if before.direct != after.direct {
        changes.push(Change::SetDirectFeatures {
            from: before.direct,
            to: after.direct,
        });
    }
    if before.direct_keep != after.direct_keep {
        changes.push(Change::SetDirectKeep {
            from: before.direct_keep,
            to: after.direct_keep,
        });
    }
    if before.server_photo != after.server_photo {
        changes.push(Change::SetServerPhoto {
            from: before.server_photo,
            to: after.server_photo,
        });
    }
    if before.link_previews != after.link_previews {
        changes.push(Change::SetLinkPreviews {
            from: before.link_previews,
            to: after.link_previews,
        });
    }
    changes
}

/// Music and videos: the switch and the key apart, for a change of one in the
/// file to leave the other as a client has just set it.
fn playback(before: PlaybackSettings, after: PlaybackSettings) -> Vec<Change> {
    let state = (before.state != after.state).then_some(Change::SetPlayback {
        from: before.state,
        to: after.state,
    });
    let key = (before.companion_key != after.companion_key).then_some(Change::SetCompanionKey {
        from: before.companion_key,
        to: after.companion_key,
    });
    state.into_iter().chain(key).collect()
}

/// Removals then additions; the order of the list does not matter.
fn admins(before: &[PublicKey], after: &[PublicKey]) -> Vec<Change> {
    let removed = before.iter().filter(|key| !after.contains(key));
    let added = after.iter().filter(|key| !before.contains(key));
    removed
        .map(|key| Change::RemoveAdmin(*key))
        .chain(added.map(|key| Change::AddAdmin(*key)))
        .collect()
}

/// Unbans, then new bans or bans whose end changed.
fn bans(before: &[BanEntry], after: &[BanEntry]) -> Vec<Change> {
    let find =
        |list: &[BanEntry], key: PublicKey| list.iter().find(|ban| ban.public_key == key).copied();
    let lifted = before
        .iter()
        .filter(|ban| find(after, ban.public_key).is_none())
        .map(|ban| Change::Unban(ban.public_key));
    let imposed = after
        .iter()
        .filter(|ban| find(before, ban.public_key) != Some(**ban))
        .map(|ban| Change::Ban(*ban));
    lifted.chain(imposed).collect()
}
