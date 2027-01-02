//! Bandeaux des actions d'un admin qui me visent (F109, F110, F111, F134,
//! F135).

use disvoice_protocol::BanExpiry;

use super::{Lang, en, fr};
use crate::app::TimeZoneChoice;

/// Bandeau d'une action d'un admin, avec le nom du serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlertText {
    /// Expulsé du serveur.
    Kicked(String),
    /// Banni, jusqu'à quand ; le fuseau sert à la date de fin.
    Banned(String, BanExpiry, TimeZoneChoice),
    /// Déplacé dans un autre canal vocal (F110).
    Moved {
        /// Nom du serveur.
        server: String,
        /// Nom du canal d'arrivée.
        channel: String,
    },
    /// Sorti du canal vocal (F111).
    Removed(String),
    /// Out of the voice channel, for a reason this version does not know.
    LeftVoice(String),
    /// The displayed channel closed to me: another one is shown (F607).
    ChannelClosed {
        /// Server name.
        server: String,
        /// Name of the channel that closed.
        channel: String,
    },
    /// The voice channel where I was closed to me (F73, F607).
    Restricted {
        /// Nom du serveur.
        server: String,
        /// Nom du canal quitté.
        channel: String,
    },
    /// Micro coupé par un admin (F109).
    Muted(String),
    /// Micro rétabli par un admin.
    Unmuted(String),
    /// Partage d'écran arrêté par un admin (F135).
    ShareStopped(String),
    /// Nommé admin.
    Promoted(String),
    /// Rôle admin retiré.
    Demoted(String),
    /// My nickname changed by an admin, with the new nickname (F283).
    NicknameChanged(String),
    /// My tagline cleared by an admin (F296).
    TaglineCleared,
    /// One of my links removed by an admin (F296).
    LinkRemoved,
    /// My profile changed by an admin, in a way this version does not know.
    ProfileChanged,
    /// My picture removed by an admin (F302).
    AvatarRemoved,
    /// The preview of one of my messages removed by an admin (F395).
    LinkPreviewRemoved,
}

impl AlertText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::alerts::text(self),
            Lang::En => en::alerts::text(self),
        }
    }
}
