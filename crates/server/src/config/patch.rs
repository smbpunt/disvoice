//! Patching of an existing file by a list of changes (F80): comments
//! and formatting stay, added blocks are
//! commented like a new file.

use disvoice_protocol::{CategoryId, ChannelId, PublicKey, RoleId};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, Value};

use super::NetworkConfig;
use super::diff::Change;
use super::document::BanEntry;
use super::render::{
    Style, admins_value, apply_ban_expiry, apply_companion_key, apply_direct, apply_direct_keep,
    apply_gif_library, apply_network, apply_playback, apply_preview_domains, apply_previews,
    apply_priority_attenuation, apply_profile, apply_server_photo, apply_storage, ban_table,
    change_defaults, change_video_limits, comments, defaults_table, direct_table, integer,
    playback_table, previews_table, profile_table, renumber, set_field, storage_table,
};
use super::vocabulary as word;
use layout::LayoutChanges;
use roles::RoleChanges;

mod layout;
mod roles;

/// The file does not contain an element that the changes target.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum PatchError {
    /// Channel to modify absent from the file.
    #[error("le canal {0} est introuvable dans le fichier")]
    MissingChannel(ChannelId),
    /// Category to modify absent from the file.
    #[error("la catégorie {0} est introuvable dans le fichier")]
    MissingCategory(CategoryId),
    /// Role to modify absent from the file.
    #[error("le rôle {0} est introuvable dans le fichier")]
    MissingRole(RoleId),
    /// Created category not found at its position.
    #[error("aucune catégorie à la position {0} du fichier")]
    MissingNewCategory(u32),
    /// A field expected as a list of blocks is not.
    #[error("« {0} » n'est pas une liste de blocs [[{0}]]")]
    NotTables(&'static str),
}

/// Applies the changes to the file, which must match the starting
/// document of the difference.
pub(crate) fn patch(file: &mut DocumentMut, changes: &[Change]) -> Result<(), PatchError> {
    let root = file.as_table_mut();
    let mut layout = LayoutChanges::default();
    // First of all: the lists that change are written with the new names.
    RoleChanges::of(changes).apply(root)?;
    for change in changes {
        apply(root, change, &mut layout)?;
    }
    layout.apply(root)?;
    renumber(file);
    Ok(())
}

/// Applies a setting change; sets aside those of layout, which
/// are applied together, as those of the roles already were.
fn apply<'a>(
    root: &mut Table,
    change: &'a Change,
    layout: &mut LayoutChanges<'a>,
) -> Result<(), PatchError> {
    match change {
        Change::Role(_) => {}
        Change::RenameServer { to, .. } => set_root(root, word::NAME, to.as_str(), comments::NAME),
        Change::SetMaxUsers { to, .. } => {
            let max = integer(u64::try_from(to.get()).unwrap_or(u64::MAX));
            set_root(root, word::MAX_USERS, max, comments::MAX_USERS);
        }
        Change::SetDefaults { from, to } => {
            let whole = || Item::Table(defaults_table(to, Style::Commented));
            let section = root.entry(word::DEFAULTS).or_insert_with(whole);
            if let Some(table) = section.as_table_mut() {
                change_defaults(table, (from, to), Style::Commented);
            }
        }
        Change::SetVideoLimits { from, to } => {
            change_video_limits(root, (*from, *to), Style::Commented);
        }
        Change::SetPriorityAttenuation { to, .. } => {
            apply_priority_attenuation(root, *to, Style::Commented);
        }
        Change::SetStorageLimits { to, .. } => set_storage(root, to),
        Change::SetGifLibrary { to, .. } => set_gif_library(root, *to),
        Change::SetProfileFeatures { to, .. } => set_profile(root, *to),
        Change::SetDirectFeatures { to, .. } => set_direct(root, |table| {
            apply_direct(table, *to, Style::Commented);
        }),
        Change::SetDirectKeep { to, .. } => set_direct(root, |table| {
            apply_direct_keep(table, *to, Style::Commented);
        }),
        Change::SetServerPhoto { to, .. } => apply_server_photo(root, *to, Style::Commented),
        Change::SetLinkPreviews { to, .. } => set_previews(root, |table| {
            apply_previews(table, *to, Style::Commented);
        }),
        Change::SetLinkPreviewDomains { to, .. } => set_previews(root, |table| {
            apply_preview_domains(table, to, Style::Commented);
        }),
        Change::SetPlayback { to, .. } => set_playback(root, |table| {
            apply_playback(table, *to, Style::Commented);
        }),
        Change::SetCompanionKey { to, .. } => set_playback(root, |table| {
            apply_companion_key(table, *to, Style::Commented);
        }),
        Change::SetNetwork(network) => set_network(root, network),
        Change::AddAdmin(key) => add_admin(root, *key),
        Change::RemoveAdmin(key) => remove_admin(root, *key),
        Change::Ban(ban) => apply_ban(root, ban)?,
        Change::Unban(key) => unban(root, *key)?,
        Change::CreateCategory { .. }
        | Change::UpdateCategory { .. }
        | Change::RenameCategory { .. }
        | Change::MoveCategory { .. }
        | Change::DeleteCategory { .. }
        | Change::CreateChannel { .. }
        | Change::RenameChannel { .. }
        | Change::MoveChannel { .. }
        | Change::UpdateChannel { .. }
        | Change::DeleteChannel { .. } => layout.add(change),
    }
    Ok(())
}

/// Root field.
fn set_root(root: &mut Table, key: &str, value: impl Into<Value>, comment: &str) {
    set_field(root, key, value.into(), comment, Style::Commented);
}

fn set_network(root: &mut Table, network: &NetworkConfig) {
    let section = root
        .entry(word::NETWORK)
        .or_insert_with(|| Item::Table(Table::new()));
    if let Some(table) = section.as_table_mut() {
        apply_network(table, network, Style::Commented);
    }
}

/// `[storage]` section, created after `[network]` if absent.
fn set_storage(root: &mut Table, limits: &disvoice_protocol::StorageLimits) {
    let section = root
        .entry(word::STORAGE)
        .or_insert_with(|| Item::Table(storage_table(limits, Style::Commented)));
    if let Some(table) = section.as_table_mut() {
        apply_storage(table, limits, Style::Commented);
    }
}

/// `gif_library` of the `[storage]` section, created after `[network]` if
/// absent (with the default limits: the file had none).
fn set_gif_library(root: &mut Table, state: disvoice_protocol::GifLibraryState) {
    let defaults = crate::files::default_limits();
    let section = root
        .entry(word::STORAGE)
        .or_insert_with(|| Item::Table(storage_table(&defaults, Style::Commented)));
    if let Some(table) = section.as_table_mut() {
        apply_gif_library(table, state, Style::Commented);
    }
}

/// `[profile]` section, created if absent.
fn set_profile(root: &mut Table, features: disvoice_protocol::ProfileFeatures) {
    let section = root
        .entry(word::PROFILE)
        .or_insert_with(|| Item::Table(profile_table(features, Style::Commented)));
    if let Some(table) = section.as_table_mut() {
        apply_profile(table, features, Style::Commented);
    }
}

/// `[direct_messages]` section, created with its defaults if absent, then
/// written by `write`.
fn set_direct(root: &mut Table, write: impl FnOnce(&mut Table)) {
    let defaults = || {
        let features = crate::server_info::DirectFeatures::default();
        let keep = disvoice_protocol::Retention::Forever;
        Item::Table(direct_table(features, keep, Style::Commented))
    };
    let section = root.entry(word::DIRECT_MESSAGES).or_insert_with(defaults);
    if let Some(table) = section.as_table_mut() {
        write(table);
    }
}

/// `[link_previews]` section, created if absent (previews enabled, lists
/// empty: the file had none).
fn set_previews(root: &mut Table, write: impl FnOnce(&mut Table)) {
    let defaults = || {
        let (state, domains) = (disvoice_protocol::FeatureState::Enabled, Default::default());
        Item::Table(previews_table(state, &domains, Style::Commented))
    };
    let section = root.entry(word::LINK_PREVIEWS).or_insert_with(defaults);
    if let Some(table) = section.as_table_mut() {
        write(table);
    }
}

/// `[playback]` section, created if absent (music and videos enabled, no
/// music program: the file had none).
fn set_playback(root: &mut Table, write: impl FnOnce(&mut Table)) {
    let defaults = || Item::Table(playback_table(Default::default(), Style::Commented));
    let section = root.entry(word::PLAYBACK).or_insert_with(defaults);
    if let Some(table) = section.as_table_mut() {
        write(table);
    }
}

fn remove_admin(root: &mut Table, key: PublicKey) {
    if let Some(admins) = root.get_mut(word::ADMINS).and_then(Item::as_array_mut) {
        admins.retain(|value| value_key(value) != Some(key));
    }
}

fn unban(root: &mut Table, key: PublicKey) -> Result<(), PatchError> {
    if let Some(bans) = tables_mut(root, word::BANS)? {
        bans.retain(|table| table_key(table) != Some(key));
    }
    Ok(())
}

fn add_admin(root: &mut Table, key: PublicKey) {
    match root.get_mut(word::ADMINS).and_then(Item::as_array_mut) {
        Some(admins) => {
            if !admins.iter().any(|value| value_key(value) == Some(key)) {
                admins.push(key.to_hex());
            }
        }
        None => {
            let admins = admins_value(&[key]);
            set_field(
                root,
                word::ADMINS,
                admins,
                comments::ADMINS,
                Style::Commented,
            );
        }
    }
}

/// New ban (added block) or end date changed.
fn apply_ban(root: &mut Table, ban: &BanEntry) -> Result<(), PatchError> {
    let bans = tables_or_new(root, word::BANS)?;
    let existing = bans
        .iter_mut()
        .find(|table| table_key(table) == Some(ban.public_key));
    match existing {
        Some(table) => apply_ban_expiry(table, ban.expiry, Style::Commented),
        None => bans.push(ban_table(ban, Style::Commented)),
    }
    Ok(())
}

/// `[[key]]` blocks of a table, if there are any.
fn tables_mut<'a>(
    table: &'a mut Table,
    key: &'static str,
) -> Result<Option<&'a mut ArrayOfTables>, PatchError> {
    match table.get_mut(key) {
        None => Ok(None),
        Some(item) => item
            .as_array_of_tables_mut()
            .map(Some)
            .ok_or(PatchError::NotTables(key)),
    }
}

/// `[[key]]` blocks of a table, created empty if needed (a `key = []`
/// becomes a list of blocks).
fn tables_or_new<'a>(
    table: &'a mut Table,
    key: &'static str,
) -> Result<&'a mut ArrayOfTables, PatchError> {
    let item = table
        .entry(key)
        .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
    if item.as_array().is_some_and(|array| array.is_empty()) {
        *item = Item::ArrayOfTables(ArrayOfTables::new());
    }
    item.as_array_of_tables_mut()
        .ok_or(PatchError::NotTables(key))
}

/// Public key of a text value.
fn value_key(value: &Value) -> Option<PublicKey> {
    value
        .as_str()
        .and_then(|text| PublicKey::from_hex(text).ok())
}

/// Public key of a `[[bans]]` block.
fn table_key(table: &Table) -> Option<PublicKey> {
    table
        .get(word::PUBLIC_KEY)
        .and_then(Item::as_value)
        .and_then(value_key)
}

/// Identifier of a channel or category block.
fn table_id(table: &Table) -> Option<u64> {
    table
        .get(word::ID)
        .and_then(Item::as_integer)
        .and_then(|id| u64::try_from(id).ok())
}
