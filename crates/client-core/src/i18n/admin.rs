//! Menu d'administration et modération vocale (F13, F26, F40, F41, F57,
//! F73, F108 à F111, F119) : libellés, règles de saisie, confirmations et
//! nom des requêtes, pour expliquer un refus du serveur.

use disvoice_protocol::{ChannelAudience, HistoryMode, Role, ServerAccess, SharePolicy};

use super::{Lang, en, fr};
use crate::app::BanChoice;

/// Requête d'administration ou de modération, nommée dans un refus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminAction {
    /// Débit d'un canal vocal (F26).
    Bitrate,
    /// Historique d'un canal (F57).
    History,
    /// Accès à un canal (F73).
    Audience,
    /// Droit de partager l'écran (F119).
    SharePolicy,
    /// Changement de rôle.
    SetRole,
    /// Suppression du mot de passe du serveur.
    RemovePassword,
    /// Création d'une catégorie.
    CreateCategory,
    /// Création d'un canal.
    CreateChannel,
    /// Renommage d'une catégorie ou d'un canal.
    Rename,
    /// Déplacement d'une catégorie.
    MoveCategory,
    /// Déplacement d'un canal.
    MoveChannel,
    /// Suppression d'une catégorie.
    DeleteCategory,
    /// Suppression d'un canal.
    DeleteChannel,
    /// Expulsion.
    Kick,
    /// Bannissement (F41).
    Ban,
    /// Renommage du serveur.
    RenameServer,
    /// Changement du mot de passe du serveur.
    SetPassword,
    /// Coupure du micro par un admin (F108).
    ServerMute,
    /// Rétablissement du micro.
    ServerUnmute,
    /// Déplacement d'un participant (F110).
    MoveVoice,
    /// Sortie du vocal (F111).
    RemoveFromVoice,
}

/// Libellé court du menu d'administration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminLabel {
    /// Nom d'une requête.
    Action(AdminAction),
    /// Serveur déconnecté pendant l'action.
    NotConnected,
    /// Règle des noms de catégorie et de canal.
    NameRule,
    /// Règle du nom du serveur.
    ServerNameRule,
    /// Règle du mot de passe du serveur.
    PasswordRule,
    /// Durée de bannissement au-delà de la borne.
    DurationTooLong,
    /// Durée de bannissement mal écrite.
    DurationInvalid,
    /// Accès au serveur.
    Access(ServerAccess),
    /// Canal hors catégorie.
    NoCategory,
    /// Historique d'un canal.
    HistoryMode(HistoryMode),
    /// Accès à un canal.
    ChannelAudience(ChannelAudience),
    /// Droit de partager l'écran d'un canal.
    SharePolicy(SharePolicy),
    /// Bouton qui donne ce rôle.
    GiveRole(Role),
    /// Durée de bannissement proposée.
    BanChoice(BanChoice),
}

impl AdminLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::admin::label(self),
            Lang::En => en::admin::label(self),
        }
    }
}

/// Phrase du menu d'administration, avec ses paramètres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminText {
    /// Refus du serveur : la requête et la raison.
    Failed {
        /// Requête refusée.
        action: AdminAction,
        /// Raison du refus.
        reason: String,
    },
    /// Confirmation avant de supprimer cette catégorie.
    ConfirmDeleteCategory(String),
    /// Confirmation avant de supprimer ce canal.
    ConfirmDeleteChannel(String),
    /// Confirmation avant d'expulser ce membre.
    ConfirmKick(String),
}

impl AdminText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::admin::text(self),
            Lang::En => en::admin::text(self),
        }
    }
}
