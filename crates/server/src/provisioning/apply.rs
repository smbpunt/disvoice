//! Exécution d'un plan validé sur le stockage, d'un seul tenant (F83), et
//! liste de ce qu'il faut annoncer aux sessions. Ne connaît que des traits :
//! les mêmes scénarios passent en mémoire et en SQLite.

use std::collections::HashMap;

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryInfo, ChannelId, ChannelInfo, Position, PublicKey, Role,
    ServerName, Timestamp, UserId, VideoBitrate,
};

use crate::administration::{LimitsWriter, SettingsWriter};
use crate::config::{BanEntry, Change, ChannelEntry, ConfigDocument, MaxUsers, Parent, Plan};
use crate::layout::{Applied, CategoryWriter, ChannelDraft, ChannelWriter};
use crate::moderation::{AdminKeys, BanRecord, BanWriter};
use crate::server_info::{Layout, LayoutStore};
use crate::storage::StoreError;

/// Exécution d'un travail d'un seul tenant : ses écritures sont toutes
/// gardées s'il réussit, toutes annulées s'il échoue.
pub(crate) trait Atomic: Sized {
    /// Exécute `job` dans une transaction.
    fn atomically<R, E: From<StoreError>>(
        &mut self,
        job: impl FnOnce(&mut Self) -> Result<R, E>,
    ) -> Result<R, E>;
}

/// Tout ce qu'une application de configuration écrit, et la disposition
/// qu'elle relit avant et après.
pub(crate) trait ConfigWriter:
    LayoutStore + CategoryWriter + ChannelWriter + AdminKeys + BanWriter + SettingsWriter + LimitsWriter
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
{
}

/// Date des écritures, et admin qui les demande (aucun pour le fichier).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    /// Date de l'application.
    pub(crate) now: Timestamp,
    /// Auteur des bannissements.
    pub(crate) author: Option<UserId>,
}

/// Ce qu'une application a changé et que les sessions doivent apprendre.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Effects {
    /// Disposition avant et après, si elle a changé.
    pub(crate) layout: Option<Applied>,
    /// Nouveau nom du serveur.
    pub(crate) server_name: Option<ServerName>,
    /// Nouveau maximum d'utilisateurs.
    pub(crate) max_users: Option<MaxUsers>,
    /// Nouveau débit par défaut.
    pub(crate) default_bitrate: Option<Bitrate>,
    /// Nouveau plafond de débit d'un partage d'écran (F125).
    pub(crate) share_max_bitrate: Option<VideoBitrate>,
    /// Clés entrées dans les admins ou sorties, et leur nouveau rôle.
    pub(crate) roles: Vec<(PublicKey, Role)>,
    /// Bannissements posés ou prolongés.
    pub(crate) bans: Vec<BanEntry>,
}

/// Échec d'une application ; la transaction de l'appelant est annulée.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ApplyError {
    /// Le plan change le réseau : refusé avant d'arriver ici.
    #[error("le réseau ne se change pas à chaud")]
    NetworkChange,
    /// Un élément du document cible n'a ni identifiant ni création.
    #[error("élément du document sans identifiant après les créations")]
    MissingId,
    /// Erreur de stockage.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Identifiants attribués aux éléments créés, par emplacement dans le
/// document cible.
#[derive(Debug, Default)]
struct Created {
    categories: HashMap<Position, CategoryId>,
    channels: HashMap<(Option<CategoryId>, Position), ChannelId>,
}

/// Applique `plan`, qui mène l'état courant à `target`, et rend ce qu'il
/// faut annoncer. À exécuter dans `Atomic::atomically` : une erreur laisse
/// des écritures partielles que seule la transaction annule.
///
/// Créations et réglages d'abord ; puis toute la disposition est écrite
/// telle que dans `target` (noms, places, réglages des canaux : c'est ce
/// qui porte renommages, déplacements et modifications) ; les suppressions
/// viennent en dernier, canaux avant catégories.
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

/// Exécute un changement : réglages, admins et bannissements tout de suite,
/// créations et suppressions de la disposition ; le reste est porté par
/// l'écriture de la disposition cible.
fn execute<S: ConfigWriter>(
    store: &mut S,
    change: &Change,
    stamp: Stamp,
    created: &mut Created,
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

/// Admins et bannissements, par clé publique.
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
        }
        Change::RenameServer { .. }
        | Change::SetMaxUsers { .. }
        | Change::SetDefaultBitrate { .. }
        | Change::SetShareMaxBitrate { .. }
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
    };
    let id = store.insert_channel(&draft)?;
    created.channels.insert((category_id, position), id);
    Ok(())
}

/// Disposition décrite par `target`, avec les identifiants attribués aux
/// créations ; les positions sont les rangs dans le document.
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
        });
    }
    Ok(())
}

/// Rang dans une liste du document ; le document tient en 32 Kio, bien
/// en deçà de `u32::MAX` éléments.
fn rank(index: usize) -> Position {
    Position(u32::try_from(index).unwrap_or(u32::MAX))
}
