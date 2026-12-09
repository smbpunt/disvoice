//! Document de configuration version 2 : tout l'état administrable du
//! serveur (F76), validé à la construction.

use std::collections::HashSet;
use std::hash::Hash;

use disvoice_protocol::{
    BanExpiry, Bitrate, CategoryId, CategoryName, ChannelAudience, ChannelFormatting, ChannelId,
    ChannelKind, ChannelName, HistoryMode, PublicKey, ServerName, VideoBitrate,
};

use super::{MaxUsers, NetworkConfig};

/// Seule version du format de fichier acceptée par le moteur.
pub(crate) const SUPPORTED_VERSION: i64 = 2;

/// Réglages du serveur modifiables à chaud.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerSettings {
    /// Nom du serveur.
    pub(crate) name: ServerName,
    /// Nombre maximum d'utilisateurs connectés.
    pub(crate) max_users: MaxUsers,
    /// Débit des nouveaux canaux vocaux.
    pub(crate) default_bitrate: Bitrate,
    /// Plafond de débit d'un partage d'écran (F125).
    pub(crate) share_max_bitrate: VideoBitrate,
}

/// Bannissement d'une clé publique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BanEntry {
    /// Clé bannie.
    pub(crate) public_key: PublicKey,
    /// Définitif ou date de fin absolue.
    pub(crate) expiry: BanExpiry,
}

/// Réglages propres d'un canal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChannelSettings {
    /// Texte, ou vocal avec son débit et son droit de partager.
    pub(crate) kind: ChannelKind,
    /// Historique complet ou depuis l'arrivée.
    pub(crate) history: HistoryMode,
    /// Tous, ou réservé aux admins.
    pub(crate) audience: ChannelAudience,
    /// Texte mis en forme ou brut (F199).
    pub(crate) formatting: ChannelFormatting,
}

/// Canal du document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChannelEntry {
    /// Identifiant stable ; `None` : canal à créer, le serveur attribuera
    /// l'identifiant.
    pub(crate) id: Option<ChannelId>,
    /// Nom affiché.
    pub(crate) name: ChannelName,
    /// Type, débit, historique, accès.
    pub(crate) settings: ChannelSettings,
}

/// Catégorie du document et ses canaux, dans l'ordre d'affichage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CategoryEntry {
    /// Identifiant stable ; `None` : catégorie à créer.
    pub(crate) id: Option<CategoryId>,
    /// Nom affiché.
    pub(crate) name: CategoryName,
    /// Canaux de la catégorie, dans l'ordre.
    pub(crate) channels: Vec<ChannelEntry>,
}

/// Contenu brut d'un document, avant validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DocumentParts {
    /// Nom, maximum d'utilisateurs, débit par défaut.
    pub(crate) settings: ServerSettings,
    /// Adresse et ports, appliqués au redémarrage seulement (F79).
    pub(crate) network: NetworkConfig,
    /// Clés publiques des admins.
    pub(crate) admins: Vec<PublicKey>,
    /// Bannissements.
    pub(crate) bans: Vec<BanEntry>,
    /// Canaux hors catégorie, affichés avant les catégories.
    pub(crate) channels: Vec<ChannelEntry>,
    /// Catégories, dans l'ordre.
    pub(crate) categories: Vec<CategoryEntry>,
}

/// Incohérence interne d'un document.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum DocumentError {
    /// Une clé apparaît deux fois dans `admins`.
    #[error("la clé {0} apparaît deux fois dans admins")]
    DuplicateAdmin(PublicKey),
    /// Une clé est bannie deux fois.
    #[error("la clé {0} apparaît dans deux blocs [[bans]]")]
    DuplicateBan(PublicKey),
    /// Deux canaux portent le même identifiant (F77).
    #[error("l'identifiant de canal {0} apparaît deux fois")]
    DuplicateChannelId(ChannelId),
    /// Deux catégories portent le même identifiant (F77).
    #[error("l'identifiant de catégorie {0} apparaît deux fois")]
    DuplicateCategoryId(CategoryId),
    /// Ports WebSocket et audio identiques.
    #[error("websocket_port et audio_port doivent être différents")]
    SamePorts,
}

/// État administrable complet du serveur, cohérent par construction :
/// aucun identifiant, admin ou bannissement en double, ports distincts.
/// Le contenu est en boîte : le document voyage dans des `enum` (décisions
/// du miroir) qui restent ainsi petits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfigDocument {
    parts: Box<DocumentParts>,
}

impl ConfigDocument {
    /// Valide et construit le document.
    pub(crate) fn new(parts: DocumentParts) -> Result<Self, DocumentError> {
        let network = &parts.network;
        if network.websocket_port != 0 && network.websocket_port == network.audio_port {
            return Err(DocumentError::SamePorts);
        }
        first_duplicate(parts.admins.iter().copied())
            .map_or(Ok(()), |key| Err(DocumentError::DuplicateAdmin(key)))?;
        first_duplicate(parts.bans.iter().map(|ban| ban.public_key))
            .map_or(Ok(()), |key| Err(DocumentError::DuplicateBan(key)))?;
        first_duplicate(parts.categories.iter().filter_map(|category| category.id))
            .map_or(Ok(()), |id| Err(DocumentError::DuplicateCategoryId(id)))?;
        let channel_ids = all_channels(&parts.channels, &parts.categories).filter_map(|c| c.id);
        first_duplicate(channel_ids)
            .map_or(Ok(()), |id| Err(DocumentError::DuplicateChannelId(id)))?;
        Ok(Self {
            parts: Box::new(parts),
        })
    }

    /// Nom, maximum d'utilisateurs, débit par défaut.
    pub(crate) fn settings(&self) -> &ServerSettings {
        &self.parts.settings
    }

    /// Adresse et ports.
    pub(crate) fn network(&self) -> &NetworkConfig {
        &self.parts.network
    }

    /// Clés publiques des admins.
    pub(crate) fn admins(&self) -> &[PublicKey] {
        &self.parts.admins
    }

    /// Bannissements.
    pub(crate) fn bans(&self) -> &[BanEntry] {
        &self.parts.bans
    }

    /// Canaux hors catégorie.
    pub(crate) fn channels(&self) -> &[ChannelEntry] {
        &self.parts.channels
    }

    /// Catégories et leurs canaux.
    pub(crate) fn categories(&self) -> &[CategoryEntry] {
        &self.parts.categories
    }
}

/// Tous les canaux, hors catégorie d'abord, puis catégorie par catégorie.
pub(crate) fn all_channels<'a>(
    channels: &'a [ChannelEntry],
    categories: &'a [CategoryEntry],
) -> impl Iterator<Item = &'a ChannelEntry> {
    channels
        .iter()
        .chain(categories.iter().flat_map(|category| &category.channels))
}

/// Premier élément déjà vu dans la séquence.
fn first_duplicate<T: Eq + Hash + Copy>(items: impl Iterator<Item = T>) -> Option<T> {
    let mut seen = HashSet::new();
    items.into_iter().find(|item| !seen.insert(*item))
}
