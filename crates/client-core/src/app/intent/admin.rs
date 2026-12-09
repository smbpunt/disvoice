//! Actions du menu d'administration (F13, F26, F40, F41, F57, F73, F119)
//! et de modération vocale d'un participant (F108, F110, F111).

use disvoice_protocol::{
    CategoryId, ChannelAudience, ChannelFormatting, ChannelId, HistoryMode, Role, ServerMute,
    SharePolicy, UserId,
};

use super::Step;
use crate::app::view::ChannelKindView;

/// Onglet du menu d'administration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdminTab {
    /// Catégories et canaux (F13, F26).
    Channels,
    /// Membres : expulser, bannir, promouvoir (F41).
    Members,
    /// Nom et mot de passe du serveur.
    Server,
}

/// Catégorie ou canal visé par une action d'administration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdminTarget {
    /// Catégorie.
    Category(CategoryId),
    /// Canal.
    Channel(ChannelId),
}

/// Durée de bannissement proposée (F41).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BanChoice {
    /// Une heure.
    Hour,
    /// Un jour.
    Day,
    /// Une semaine.
    Week,
    /// Trente jours.
    Month,
    /// Durée saisie dans [`Field::BanDuration`].
    Custom,
    /// Définitif.
    Permanent,
}

impl BanChoice {
    /// Tous les choix, dans l'ordre d'affichage.
    pub const ALL: [BanChoice; 6] = [
        BanChoice::Hour,
        BanChoice::Day,
        BanChoice::Week,
        BanChoice::Month,
        BanChoice::Custom,
        BanChoice::Permanent,
    ];
}

/// Action du menu d'administration (F13, F26, F40, F41), réservé aux
/// admins ; le serveur reste seul juge des droits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminIntent {
    /// Ouvre le menu pour le serveur affiché.
    Open,
    /// Change d'onglet.
    ShowTab(AdminTab),
    /// Crée une catégorie nommée par [`Field::NewCategory`].
    CreateCategory,
    /// Type du prochain canal créé.
    SetNewChannelKind(ChannelKindView),
    /// Catégorie du prochain canal créé (`None` : hors catégorie).
    SetNewChannelCategory(Option<CategoryId>),
    /// Crée un canal nommé par [`Field::NewChannel`].
    CreateChannel,
    /// Commence à renommer une catégorie ou un canal.
    StartRename(AdminTarget),
    /// Valide le nouveau nom saisi dans [`Field::Rename`].
    ConfirmRename,
    /// Monte ou descend une catégorie ou un canal parmi ses voisins.
    Move(AdminTarget, Step),
    /// Range un canal dans la catégorie suivante (puis hors catégorie).
    MoveToNextCategory(ChannelId),
    /// Supprime une catégorie ou un canal, après confirmation.
    Delete(AdminTarget),
    /// Débit d'un canal vocal, par pas de 16 kbit/s (F26).
    StepBitrate(ChannelId, Step),
    /// Historique d'un canal : complet ou depuis l'arrivée (F57).
    SetChannelHistory(ChannelId, HistoryMode),
    /// Canal pour tous ou réservé aux admins (F73).
    SetChannelAudience(ChannelId, ChannelAudience),
    /// Droit de partager l'écran dans un canal vocal (F119).
    SetChannelShare(ChannelId, SharePolicy),
    /// Mise en forme du chat d'un canal : activée ou désactivée (F199).
    SetChannelFormatting(ChannelId, ChannelFormatting),
    /// Expulse un utilisateur, après confirmation.
    Kick(UserId),
    /// Ouvre le choix de la durée de bannissement d'un utilisateur.
    StartBan(UserId),
    /// Choisit la durée du bannissement en cours.
    SelectBan(BanChoice),
    /// Valide le bannissement en cours.
    ConfirmBan,
    /// Promeut ou rétrograde un utilisateur.
    SetRole(UserId, Role),
    /// Renomme le serveur avec [`Field::ServerName`].
    RenameServer,
    /// Protège le serveur par le mot de passe de [`Field::ServerPassword`].
    SetPassword,
    /// Rend le serveur public (sans mot de passe).
    MakePublic,
    /// Confirme l'action en attente (suppression, expulsion).
    Confirm,
}

/// Modération vocale d'un participant (F108, F110, F111), proposée aux
/// seuls admins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Moderation {
    /// Coupe ou rétablit son micro (F108).
    ServerMute(UserId, ServerMute),
    /// Le déplace vers un autre canal vocal (F110).
    Move(UserId, ChannelId),
    /// Le sort du vocal ; il reste connecté (F111).
    RemoveFromVoice(UserId),
}

impl Moderation {
    /// Utilisateur visé.
    pub fn target(self) -> UserId {
        match self {
            Self::ServerMute(user, _) | Self::Move(user, _) | Self::RemoveFromVoice(user) => user,
        }
    }
}
