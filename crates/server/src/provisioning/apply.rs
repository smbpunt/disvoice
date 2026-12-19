//! Execution of a validated plan on the storage, in one go (F83), and
//! list of what must be announced to the sessions. Knows only traits:
//! the same scenarios run in memory and in SQLite.

use crate::direct::DirectFeaturesWriter;
use std::collections::HashMap;

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryInfo, ChannelId, ChannelInfo, Position, PublicKey, Role,
    ServerName, StorageLimits, Timestamp, UserId, VideoBitrate,
};

use crate::administration::{LimitsWriter, SettingsWriter};
use crate::config::{BanEntry, Change, ChannelEntry, ConfigDocument, MaxUsers, Parent, Plan};
use crate::layout::{Applied, CategoryWriter, ChannelDraft, ChannelWriter};
use crate::moderation::{AdminKeys, BanRecord, BanWriter};
use crate::profile::ProfileFeaturesWriter;
use crate::server_info::{Layout, LayoutStore};
use crate::storage::StoreError;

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
    + CategoryWriter
    + ChannelWriter
    + AdminKeys
    + BanWriter
    + SettingsWriter
    + LimitsWriter
    + ProfileFeaturesWriter
    + DirectFeaturesWriter
{
}

impl<S> ConfigWriter for S where
    S: LayoutStore
        + CategoryWriter
        + ChannelWriter
        + AdminKeys
        + BanWriter
        + SettingsWriter
        + LimitsWriter
        + ProfileFeaturesWriter
        + DirectFeaturesWriter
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

/// What an application changed and that the sessions must learn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Effects {
    /// Layout before and after, if it changed.
    pub(crate) layout: Option<Applied>,
    /// New server name.
    pub(crate) server_name: Option<ServerName>,
    /// New maximum number of users.
    pub(crate) max_users: Option<MaxUsers>,
    /// New default bitrate.
    pub(crate) default_bitrate: Option<Bitrate>,
    /// New bitrate ceiling of a screen share (F125).
    pub(crate) share_max_bitrate: Option<VideoBitrate>,
    /// New maximum size of a file and quotas (F259).
    pub(crate) storage_limits: Option<StorageLimits>,
    /// New state of the GIF library (F252).
    pub(crate) gif_library: Option<disvoice_protocol::GifLibraryState>,
    /// New parts of the profile enabled (F312).
    pub(crate) profile_features: Option<disvoice_protocol::ProfileFeatures>,
    /// Direct messages and groups newly enabled or disabled (F367).
    pub(crate) direct_features: Option<crate::server_info::DirectFeatures>,
    /// Keys entered into or left from the admins, and their new role.
    pub(crate) roles: Vec<(PublicKey, Role)>,
    /// Bans set or extended.
    pub(crate) bans: Vec<BanEntry>,
    /// Bans lifted.
    pub(crate) unbans: Vec<PublicKey>,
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
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Identifiers assigned to the created elements, by location in the
/// target document.
#[derive(Debug, Default)]
struct Created {
    categories: HashMap<Position, CategoryId>,
    channels: HashMap<(Option<CategoryId>, Position), ChannelId>,
}

/// Applies `plan`, which leads the current state to `target`, and returns what
/// must be announced. To be run in `Atomic::atomically`: an error leaves
/// partial writes that only the transaction cancels.
///
/// Creations and settings first; then the whole layout is written
/// as in `target` (names, places, channel settings: this is what
/// carries renamings, moves and modifications); deletions
/// come last, channels before categories.
pub(crate) fn apply<S: ConfigWriter>(
    store: &mut S,
    plan: &Plan,
    target: &ConfigDocument,
    stamp: Stamp,
) -> Result<Effects, ApplyError> {
    let before = store.layout()?;
    let mut effects = Effects::default();
    let mut created = Created::default();
    let (deletions, others): (Vec<&Change>, Vec<&Change>) = plan
        .changes()
        .iter()
        .partition(|change| change.is_deletion());
    for change in others {
        execute(store, change, stamp, &mut created, &mut effects)?;
    }
    let layout = target_layout(target, &created)?;
    store.save_categories(&layout.categories)?;
    store.save_channels(&layout.channels)?;
    for change in deletions {
        execute(store, change, stamp, &mut created, &mut effects)?;
    }
    let after = store.layout()?;
    effects.layout = (before != after).then_some(Applied { before, after });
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
        Change::RenameServer { .. }
        | Change::SetMaxUsers { .. }
        | Change::SetDefaultBitrate { .. }
        | Change::SetShareMaxBitrate { .. }
        | Change::SetStorageLimits { .. }
        | Change::SetGifLibrary { .. } => execute_setting(store, change, effects)?,
        Change::SetProfileFeatures { to, .. } => {
            store.set_profile_features(*to)?;
            effects.profile_features = Some(*to);
        }
        Change::SetDirectFeatures { to, .. } => {
            store.set_direct_features(*to)?;
            effects.direct_features = Some(*to);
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
        Change::RenameCategory { .. }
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
        Change::SetDefaultBitrate { to, .. } => {
            store.set_default_bitrate(*to)?;
            effects.default_bitrate = Some(*to);
        }
        Change::SetShareMaxBitrate { to, .. } => {
            store.set_share_max_bitrate(*to)?;
            effects.share_max_bitrate = Some(*to);
        }
        Change::SetStorageLimits { to, .. } => {
            store.set_storage_limits(*to)?;
            effects.storage_limits = Some(*to);
        }
        Change::SetGifLibrary { to, .. } => {
            store.set_gif_library(*to)?;
            effects.gif_library = Some(*to);
        }
        Change::SetProfileFeatures { .. }
        | Change::SetDirectFeatures { .. }
        | Change::SetNetwork(_)
        | Change::AddAdmin(_)
        | Change::RemoveAdmin(_)
        | Change::Ban(_)
        | Change::Unban(_)
        | Change::CreateCategory { .. }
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
            effects.roles.push((*key, Role::Admin));
        }
        Change::RemoveAdmin(key) => {
            store.remove_admin_key(key)?;
            effects.roles.push((*key, Role::Member));
        }
        Change::Ban(ban) => {
            store.record_ban(&BanRecord {
                public_key: ban.public_key,
                banned_by: stamp.author,
                created_at: stamp.now,
                expiry: ban.expiry,
            })?;
            effects.bans.push(*ban);
        }
        Change::Unban(key) => {
            store.remove_ban(key)?;
            effects.unbans.push(*key);
        }
        Change::RenameServer { .. }
        | Change::SetMaxUsers { .. }
        | Change::SetDefaultBitrate { .. }
        | Change::SetShareMaxBitrate { .. }
        | Change::SetStorageLimits { .. }
        | Change::SetGifLibrary { .. }
        | Change::SetProfileFeatures { .. }
        | Change::SetDirectFeatures { .. }
        | Change::SetNetwork(_)
        | Change::CreateCategory { .. }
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
    let draft = ChannelDraft {
        category_id,
        name: channel.name.clone(),
        kind: channel.settings.kind,
        position,
        history: channel.settings.history,
        audience: channel.settings.audience,
        formatting: channel.settings.formatting,
        files: channel.settings.files,
        keep_files: channel.settings.keep_files,
        keep_messages: channel.settings.keep_messages,
    };
    let id = store.insert_channel(&draft)?;
    created.channels.insert((category_id, position), id);
    Ok(())
}

/// Layout described by `target`, with the identifiers assigned to the
/// creations; positions are the ranks in the document.
fn target_layout(target: &ConfigDocument, created: &Created) -> Result<Layout, ApplyError> {
    let mut layout = Layout::default();
    push_channels(&mut layout, None, target.channels(), created)?;
    for (index, category) in target.categories().iter().enumerate() {
        let position = rank(index);
        let id = match category.id {
            Some(id) => id,
            None => *created
                .categories
                .get(&position)
                .ok_or(ApplyError::MissingId)?,
        };
        layout.categories.push(CategoryInfo {
            id,
            name: category.name.clone(),
            position,
        });
        push_channels(&mut layout, Some(id), &category.channels, created)?;
    }
    Ok(layout)
}

fn push_channels(
    layout: &mut Layout,
    category_id: Option<CategoryId>,
    channels: &[ChannelEntry],
    created: &Created,
) -> Result<(), ApplyError> {
    for (index, channel) in channels.iter().enumerate() {
        let position = rank(index);
        let id = match channel.id {
            Some(id) => id,
            None => *created
                .channels
                .get(&(category_id, position))
                .ok_or(ApplyError::MissingId)?,
        };
        layout.channels.push(ChannelInfo {
            id,
            category_id,
            name: channel.name.clone(),
            kind: channel.settings.kind,
            position,
            history: channel.settings.history,
            audience: channel.settings.audience,
            formatting: channel.settings.formatting,
            files: channel.settings.files,
            keep_files: channel.settings.keep_files,
            keep_messages: channel.settings.keep_messages,
        });
    }
    Ok(())
}

/// Rank in a list of the document; the document fits in 32 KiB, well
/// below `u32::MAX` elements.
fn rank(index: usize) -> Position {
    Position(u32::try_from(index).unwrap_or(u32::MAX))
}
