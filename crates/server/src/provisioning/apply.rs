//! Execution of a validated plan on the storage, in one go (F83), and
//! list of what must be announced to the sessions. Knows only traits:
//! the same scenarios run in memory and in SQLite.

use crate::direct::DirectFeaturesWriter;
use std::collections::HashMap;

mod features;
pub(super) mod target;

use disvoice_protocol::{CategoryId, ChannelId, Position, RoleId, RoleKind, Timestamp, UserId};

use self::target::Target;
use super::effects::Effects;
use super::state::role_entries;
use crate::administration::{LimitsWriter, SettingsWriter};
use crate::channel_settings::OwnSettings;
use crate::config::{Change, ChannelEntry, ConfigDocument, Parent, Plan, RoleChange};
use crate::layout::{CategoryWriter, ChannelDraft, ChannelWriter, DefaultsWriter};
use crate::link_preview::settings::PreviewSettingsWriter;
use crate::moderation::{AdminKeys, BanRecord, BanWriter};
use crate::playback::settings::PlaybackSettingsWriter;
use crate::profile::ProfileFeaturesWriter;
use crate::roles::{NewRole, RolesReader, RolesWriter};
use crate::server_info::LayoutStore;
use crate::server_photo::ServerPhotoSwitch;
use crate::storage::StoreError;
use crate::view;

/// Execution of a job in one go: its writes are all
/// kept if it succeeds, all cancelled if it fails.
pub(crate) trait Atomic: Sized {
    /// Runs `job` in a transaction.
    fn atomically<R, E: From<StoreError>>(
        &mut self,
        job: impl FnOnce(&mut Self) -> Result<R, E>,
    ) -> Result<R, E>;
}

/// Everything a configuration application writes, and the layout
/// it re-reads before and after.
pub(crate) trait ConfigWriter:
    LayoutStore
    + RolesReader
    + RolesWriter
    + CategoryWriter
    + ChannelWriter
    + DefaultsWriter
    + AdminKeys
    + BanWriter
    + SettingsWriter
    + LimitsWriter
    + ProfileFeaturesWriter
    + DirectFeaturesWriter
    + ServerPhotoSwitch
    + PreviewSettingsWriter
    + PlaybackSettingsWriter
{
}

impl<S> ConfigWriter for S where
    S: LayoutStore
        + RolesReader
        + RolesWriter
        + CategoryWriter
        + ChannelWriter
        + DefaultsWriter
        + AdminKeys
        + BanWriter
        + SettingsWriter
        + LimitsWriter
        + ProfileFeaturesWriter
        + DirectFeaturesWriter
        + ServerPhotoSwitch
        + PreviewSettingsWriter
        + PlaybackSettingsWriter
{
}

/// Date of the writes, and admin who requests them (none for the file).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    /// Date of the application.
    pub(crate) now: Timestamp,
    /// Author of the bans.
    pub(crate) author: Option<UserId>,
}

/// Failure of an application; the caller's transaction is cancelled.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ApplyError {
    /// The plan changes the network: refused before getting here.
    #[error("the network cannot be changed live")]
    NetworkChange,
    /// An element of the target document has neither identifier nor creation.
    #[error("document element without identifier after the creations")]
    MissingId,
    /// A list quotes a role that the plan should have refused.
    #[error("unknown role in a list")]
    UnknownRole,
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Identifiers assigned to the created elements, by location in the
/// target document.
#[derive(Debug, Default)]
pub(super) struct Created {
    pub(super) roles: HashMap<Position, RoleId>,
    pub(super) categories: HashMap<Position, CategoryId>,
    pub(super) channels: HashMap<(Option<CategoryId>, Position), ChannelId>,
}

/// Applies `plan`, which leads the current state to `target`, and returns what
/// must be announced. To be run in `Atomic::atomically`: an error leaves
/// partial writes that only the transaction cancels.
///
/// Creations and settings first; then all the roles, and the whole layout, are
/// written as in `target` (names, places, settings of each level: this is what
/// carries renamings, moves and modifications); deletions
/// come last, channels before categories, then the roles that nothing quotes
/// any more.
pub(crate) fn apply<S: ConfigWriter>(
    store: &mut S,
    plan: &Plan,
    target: &ConfigDocument,
    stamp: Stamp,
) -> Result<Effects, ApplyError> {
    let before = view::Access::now(store)?;
    let mut effects = Effects::default();
    let mut created = Created::default();
    let (deletions, others): (Vec<&Change>, Vec<&Change>) = plan
        .changes()
        .iter()
        .partition(|change| change.is_deletion());
    for change in others {
        execute(store, change, stamp, &mut created, &mut effects)?;
    }
    let current = role_entries(&before.roles)?;
    let roles = target::roles((&current, target), &created)?;
    store.save_roles(&roles)?;
    let layout = Target {
        roles: &roles,
        created: &created,
    }
    .layout(target)?;
    store.save_defaults(&layout.defaults)?;
    store.save_categories(&layout.categories)?;
    store.save_channels(&layout.channels)?;
    for change in deletions {
        execute(store, change, stamp, &mut created, &mut effects)?;
    }
    let after = view::Access::now(store)?;
    let moved = before.channels.layout() != after.channels.layout()
        || before.roles.list() != after.roles.list();
    effects.rights = moved.then_some(view::Change { before, after });
    Ok(effects)
}

/// Runs a change: settings, admins and bans right away,
/// creations and deletions of the layout; the rest is carried by
/// the writing of the target layout.
fn execute<S: ConfigWriter>(
    store: &mut S,
    change: &Change,
    stamp: Stamp,
    created: &mut Created,
    effects: &mut Effects,
) -> Result<(), ApplyError> {
    match change {
        Change::Role(change) => execute_role(store, change, created)?,
        Change::RenameServer { .. }
        | Change::SetMaxUsers { .. }
        | Change::SetVideoLimits { .. }
        | Change::SetPriorityAttenuation { .. }
        | Change::SetStorageLimits { .. } => execute_setting(store, change, effects)?,
        Change::SetGifLibrary { .. }
        | Change::SetProfileFeatures { .. }
        | Change::SetDirectFeatures { .. }
        | Change::SetDirectKeep { .. }
        | Change::SetServerPhoto { .. }
        | Change::SetLinkPreviews { .. }
        | Change::SetLinkPreviewDomains { .. }
        | Change::SetPlayback { .. }
        | Change::SetCompanionKey { .. } => {
            features::execute_feature(store, change, effects)?;
        }
        Change::SetNetwork(_) => return Err(ApplyError::NetworkChange),
        Change::AddAdmin(_) | Change::RemoveAdmin(_) | Change::Ban(_) | Change::Unban(_) => {
            execute_access(store, change, stamp, effects)?;
        }
        Change::CreateCategory { name, position, .. } => {
            let id = store.insert_category(name, *position)?;
            created.categories.insert(*position, id);
        }
        Change::CreateChannel {
            channel,
            parent,
            position,
        } => create_channel(store, channel, *parent, *position, created)?,
        Change::DeleteCategory { id, .. } => store.delete_category(*id)?,
        Change::DeleteChannel { id, .. } => store.delete_channel(*id)?,
        Change::SetDefaults { .. }
        | Change::UpdateCategory { .. }
        | Change::RenameCategory { .. }
        | Change::MoveCategory { .. }
        | Change::RenameChannel { .. }
        | Change::MoveChannel { .. }
        | Change::UpdateChannel { .. } => {}
    }
    Ok(())
}

/// Server settings.
fn execute_setting<S: ConfigWriter>(
    store: &mut S,
    change: &Change,
    effects: &mut Effects,
) -> Result<(), ApplyError> {
    match change {
        Change::RenameServer { to, .. } => {
            store.set_server_name(to)?;
            effects.server_name = Some(to.clone());
        }
        Change::SetMaxUsers { to, .. } => {
            store.set_max_users(*to)?;
            effects.max_users = Some(*to);
        }
        Change::SetVideoLimits { to, .. } => {
            store.set_video_limits(*to)?;
            effects.video_limits = Some(*to);
        }
        Change::SetPriorityAttenuation { to, .. } => {
            store.set_priority_attenuation(*to)?;
            effects.priority_attenuation = Some(*to);
        }
        Change::SetStorageLimits { to, .. } => {
            store.set_storage_limits(*to)?;
            effects.storage_limits = Some(*to);
        }
        Change::Role(_)
        | Change::SetDefaults { .. }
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
        | Change::DeleteCategory { .. }
        | Change::CreateChannel { .. }
        | Change::RenameChannel { .. }
        | Change::MoveChannel { .. }
        | Change::UpdateChannel { .. }
        | Change::DeleteChannel { .. } => {}
    }
    Ok(())
}

/// Admins and bans, by public key.
fn execute_access<S: ConfigWriter>(
    store: &mut S,
    change: &Change,
    stamp: Stamp,
    effects: &mut Effects,
) -> Result<(), StoreError> {
    match change {
        Change::AddAdmin(key) => {
            store.add_admin_key(key, stamp.now)?;
            effects.admins.push(*key);
        }
        Change::RemoveAdmin(key) => {
            store.remove_admin_key(key)?;
            effects.admins.push(*key);
        }
        Change::Ban(ban) => {
            let ban = BanRecord {
                public_key: ban.public_key,
                banned_by: stamp.author,
                created_at: stamp.now,
                expiry: ban.expiry,
            };
            store.record_ban(&ban)?;
            effects.bans.push(ban);
        }
        Change::Unban(key) => {
            store.remove_ban(key)?;
            effects.unbans.push(*key);
        }
        Change::Role(_)
        | Change::RenameServer { .. }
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
        | Change::CreateCategory { .. }
        | Change::UpdateCategory { .. }
        | Change::RenameCategory { .. }
        | Change::MoveCategory { .. }
        | Change::DeleteCategory { .. }
        | Change::CreateChannel { .. }
        | Change::RenameChannel { .. }
        | Change::MoveChannel { .. }
        | Change::UpdateChannel { .. }
        | Change::DeleteChannel { .. } => {}
    }
    Ok(())
}

/// Roles created and deleted. A created one waits under everybody for the
/// writing of all the roles, which gives it its parent, its rights and its
/// place.
fn execute_role<S: ConfigWriter>(
    store: &mut S,
    change: &RoleChange,
    created: &mut Created,
) -> Result<(), ApplyError> {
    match change {
        RoleChange::Create { role, position } => {
            let roles = store.roles_now()?;
            let mut roles = roles.list().iter();
            let everyone = roles.find(|role| role.kind == RoleKind::Everyone);
            let new = NewRole {
                name: role.name.clone(),
                color: role.settings.color,
                parent: everyone.ok_or(ApplyError::MissingId)?.id,
            };
            let id = store.insert_role(&new)?;
            created.roles.insert(*position, id);
        }
        RoleChange::Delete { id, .. } => store.delete_role(*id)?,
        RoleChange::Rename { .. } | RoleChange::Update { .. } | RoleChange::Move { .. } => {}
    }
    Ok(())
}

fn create_channel<S: ConfigWriter>(
    store: &mut S,
    channel: &ChannelEntry,
    parent: Parent,
    position: Position,
    created: &mut Created,
) -> Result<(), ApplyError> {
    let category_id = match parent {
        Parent::Root => None,
        Parent::Category(id) => Some(id),
        Parent::NewCategory(at) => Some(*created.categories.get(&at).ok_or(ApplyError::MissingId)?),
    };
    // Its settings come with the whole layout.
    let draft = ChannelDraft {
        category_id,
        name: channel.name.clone(),
        channel_type: channel.settings.channel_type,
        position,
        own: OwnSettings::default(),
    };
    let id = store.insert_channel(&draft)?;
    created.channels.insert((category_id, position), id);
    Ok(())
}

/// Rank in a list of the document; the document fits in 32 KiB, well
/// below `u32::MAX` elements.
fn rank(index: usize) -> Position {
    Position(u32::try_from(index).unwrap_or(u32::MAX))
}
