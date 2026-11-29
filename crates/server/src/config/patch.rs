//! Retouche d'un fichier existant par une liste de changements (F80) : les
//! commentaires et la mise en forme restent, les blocs ajoutés sont
//! commentés comme un fichier neuf.

use disvoice_protocol::{CategoryId, ChannelId, PublicKey};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, Value};

use super::NetworkConfig;
use super::diff::Change;
use super::document::BanEntry;
use super::render::{
    Style, admins_value, apply_ban_expiry, apply_network, ban_table, comments, integer, renumber,
    set_field,
};
use super::vocabulary as word;
use layout::LayoutChanges;

mod layout;

/// Le fichier ne contient pas un élément que les changements visent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum PatchError {
    /// Canal à modifier absent du fichier.
    #[error("le canal {0} est introuvable dans le fichier")]
    MissingChannel(ChannelId),
    /// Catégorie à modifier absente du fichier.
    #[error("la catégorie {0} est introuvable dans le fichier")]
    MissingCategory(CategoryId),
    /// Catégorie créée introuvable à sa position.
    #[error("aucune catégorie à la position {0} du fichier")]
    MissingNewCategory(u32),
    /// Un champ attendu comme liste de blocs ne l'est pas.
    #[error("« {0} » n'est pas une liste de blocs [[{0}]]")]
    NotTables(&'static str),
}

/// Applique les changements au fichier, qui doit correspondre au document
/// de départ de la différence.
pub(crate) fn patch(file: &mut DocumentMut, changes: &[Change]) -> Result<(), PatchError> {
    let root = file.as_table_mut();
    let mut layout = LayoutChanges::default();
    for change in changes {
        apply(root, change, &mut layout)?;
    }
    layout.apply(root)?;
    renumber(file);
    Ok(())
}

/// Applique un changement de réglage ; range ceux de disposition, qui
/// s'appliquent ensemble.
fn apply<'a>(
    root: &mut Table,
    change: &'a Change,
    layout: &mut LayoutChanges<'a>,
) -> Result<(), PatchError> {
    match change {
        Change::RenameServer { to, .. } => set_root(root, word::NAME, to.as_str(), comments::NAME),
        Change::SetMaxUsers { to, .. } => {
            let max = integer(u64::try_from(to.get()).unwrap_or(u64::MAX));
            set_root(root, word::MAX_USERS, max, comments::MAX_USERS);
        }
        Change::SetDefaultBitrate { to, .. } => {
            let kbps = i64::from(to.kbps());
            set_root(root, word::DEFAULT_BITRATE, kbps, comments::DEFAULT_BITRATE);
        }
        Change::SetShareMaxBitrate { to, .. } => {
            let kbps = i64::from(to.kbps());
            set_root(
                root,
                word::SHARE_MAX_BITRATE,
                kbps,
                comments::SHARE_MAX_BITRATE,
            );
        }
        Change::SetNetwork(network) => set_network(root, network),
        Change::AddAdmin(key) => add_admin(root, *key),
        Change::RemoveAdmin(key) => remove_admin(root, *key),
        Change::Ban(ban) => apply_ban(root, ban)?,
        Change::Unban(key) => unban(root, *key)?,
        Change::CreateCategory { .. }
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

/// Champ de la racine.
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

/// Bannissement nouveau (bloc ajouté) ou date de fin changée.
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

/// Blocs `[[key]]` d'une table, s'il y en a.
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

/// Blocs `[[key]]` d'une table, créés vides au besoin (un `key = []`
/// devient une liste de blocs).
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

/// Clé publique d'une valeur texte.
fn value_key(value: &Value) -> Option<PublicKey> {
    value
        .as_str()
        .and_then(|text| PublicKey::from_hex(text).ok())
}

/// Clé publique d'un bloc `[[bans]]`.
fn table_key(table: &Table) -> Option<PublicKey> {
    table
        .get(word::PUBLIC_KEY)
        .and_then(Item::as_value)
        .and_then(value_key)
}

/// Identifiant d'un bloc de canal ou de catégorie.
fn table_id(table: &Table) -> Option<u64> {
    table
        .get(word::ID)
        .and_then(Item::as_integer)
        .and_then(|id| u64::try_from(id).ok())
}
