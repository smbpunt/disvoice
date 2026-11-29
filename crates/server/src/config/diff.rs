//! Différence entre deux documents, sous forme de changements unitaires.
//!
//! Elle sert dans les deux sens : fichier vers base (`avant` = état de la
//! base, `après` = fichier) et base vers fichier (`avant` = fichier,
//! `après` = état de la base). Un élément sans identifiant dans `avant` est
//! une création pas encore faite : il est ignoré.

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryName, ChannelId, ChannelName, Position, PublicKey, ServerName,
    VideoBitrate,
};

use super::document::{BanEntry, ChannelEntry, ChannelSettings, ConfigDocument, ServerSettings};
use super::{MaxUsers, NetworkConfig};

mod layout;

/// Emplacement d'un canal dans le document cible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Parent {
    /// Hors catégorie.
    Root,
    /// Dans une catégorie qui a un identifiant.
    Category(CategoryId),
    /// Dans la catégorie créée à cette position, encore sans identifiant.
    NewCategory(Position),
}

/// Un changement unitaire. Les positions sont celles du document cible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Change {
    /// Nouveau nom du serveur.
    RenameServer { from: ServerName, to: ServerName },
    /// Nouveau maximum d'utilisateurs.
    SetMaxUsers { from: MaxUsers, to: MaxUsers },
    /// Nouveau débit par défaut.
    SetDefaultBitrate { from: Bitrate, to: Bitrate },
    /// Nouveau plafond de débit d'un partage d'écran (F125).
    SetShareMaxBitrate {
        from: VideoBitrate,
        to: VideoBitrate,
    },
    /// Réseau modifié, appliqué au redémarrage seulement (F79).
    SetNetwork(NetworkConfig),
    /// Clé ajoutée aux admins.
    AddAdmin(PublicKey),
    /// Clé retirée des admins.
    RemoveAdmin(PublicKey),
    /// Clé bannie, ou date de fin changée.
    Ban(BanEntry),
    /// Clé débannie.
    Unban(PublicKey),
    /// Catégorie créée ; l'identifiant n'est connu que dans le sens base
    /// vers fichier.
    CreateCategory {
        id: Option<CategoryId>,
        name: CategoryName,
        position: Position,
    },
    /// Catégorie renommée, sans perte (F77).
    RenameCategory {
        id: CategoryId,
        from: CategoryName,
        to: CategoryName,
    },
    /// Catégorie déplacée.
    MoveCategory {
        id: CategoryId,
        name: CategoryName,
        position: Position,
    },
    /// Catégorie supprimée (F83).
    DeleteCategory { id: CategoryId, name: CategoryName },
    /// Canal créé.
    CreateChannel {
        channel: ChannelEntry,
        parent: Parent,
        position: Position,
    },
    /// Canal renommé, historique conservé (F77).
    RenameChannel {
        id: ChannelId,
        from: ChannelName,
        to: ChannelName,
    },
    /// Canal déplacé, dans sa catégorie ou dans une autre.
    MoveChannel {
        id: ChannelId,
        name: ChannelName,
        parent: Parent,
        position: Position,
    },
    /// Type, débit, droit de partager, historique ou accès d'un canal
    /// modifié.
    UpdateChannel {
        id: ChannelId,
        name: ChannelName,
        from: ChannelSettings,
        to: ChannelSettings,
    },
    /// Canal supprimé avec son historique (F83).
    DeleteChannel { id: ChannelId, name: ChannelName },
}

impl Change {
    /// Le changement détruit-il des données (canal ou catégorie) ?
    pub(crate) fn is_deletion(&self) -> bool {
        match self {
            Change::DeleteCategory { .. } | Change::DeleteChannel { .. } => true,
            Change::RenameServer { .. }
            | Change::SetMaxUsers { .. }
            | Change::SetDefaultBitrate { .. }
            | Change::SetShareMaxBitrate { .. }
            | Change::SetNetwork(_)
            | Change::AddAdmin(_)
            | Change::RemoveAdmin(_)
            | Change::Ban(_)
            | Change::Unban(_)
            | Change::CreateCategory { .. }
            | Change::RenameCategory { .. }
            | Change::MoveCategory { .. }
            | Change::CreateChannel { .. }
            | Change::RenameChannel { .. }
            | Change::MoveChannel { .. }
            | Change::UpdateChannel { .. } => false,
        }
    }
}

/// Changements qui font passer de `before` à `after`, dans un ordre
/// applicable : réglages, admins, bannissements, créations et
/// modifications, puis suppressions de canaux et enfin de catégories.
pub(crate) fn diff(before: &ConfigDocument, after: &ConfigDocument) -> Vec<Change> {
    let mut changes = settings(before.settings(), after.settings());
    if before.network() != after.network() {
        changes.push(Change::SetNetwork(after.network().clone()));
    }
    changes.extend(admins(before.admins(), after.admins()));
    changes.extend(bans(before.bans(), after.bans()));
    changes.extend(layout::diff_layout(before, after));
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
    if before.default_bitrate != after.default_bitrate {
        changes.push(Change::SetDefaultBitrate {
            from: before.default_bitrate,
            to: after.default_bitrate,
        });
    }
    if before.share_max_bitrate != after.share_max_bitrate {
        changes.push(Change::SetShareMaxBitrate {
            from: before.share_max_bitrate,
            to: after.share_max_bitrate,
        });
    }
    changes
}

/// Retraits puis ajouts ; l'ordre de la liste ne compte pas.
fn admins(before: &[PublicKey], after: &[PublicKey]) -> Vec<Change> {
    let removed = before.iter().filter(|key| !after.contains(key));
    let added = after.iter().filter(|key| !before.contains(key));
    removed
        .map(|key| Change::RemoveAdmin(*key))
        .chain(added.map(|key| Change::AddAdmin(*key)))
        .collect()
}

/// Débannissements, puis bannissements nouveaux ou dont la fin a changé.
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
