//! Vocal : barre du canal actif, boutons micro et casque, participants et
//! modération vocale (F07, F12, F21, F108 à F111, F139), barre d'appel
//! (F166, F182), vue d'appel et membres en ligne (F181, F183).

use super::{Lang, en, fr};
use crate::app::{CallStatus, VoiceLinkView};
use crate::audio::MuteState;

/// Libellé court du vocal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceLabel {
    /// Canal vocal dont le nom n'est pas encore connu.
    UnnamedChannel,
    /// État de la liaison vocale.
    Link(VoiceLinkView),
    /// Bulle du bouton micro, selon l'état.
    MicHint(MuteState),
    /// Bulle du bouton casque, selon l'état.
    DeafenHint(MuteState),
    /// Bulle du bouton micro quand un admin l'a coupé (F109).
    MicMutedByAdmin,
    /// Modération : rétablir le micro (F108).
    ServerUnmute,
    /// Modération : couper le micro.
    ServerMute,
    /// Modération : sortir du vocal (F111).
    RemoveFromVoice,
    /// Titre du menu de modération vocale, en capitales (F108).
    ModerationTitle,
    /// Bulle d'un participant, qui ouvre sa fiche (F24).
    UserCard,
    /// Bouton de la barre d'appel qui quitte le vocal (F182).
    Leave,
    /// Curseur du volume des voix de la barre d'appel (F182).
    VoiceVolume,
    /// Bulle du salon nommé par la barre d'appel, qui ramène à la vue
    /// d'appel (F166).
    BackToCall,
    /// État sous le nom d'un participant de la vue d'appel (F181).
    Status(CallStatus),
    /// Bulle du bouton de la vue d'appel qui ouvre le chat du salon (F184).
    OpenChat,
}

impl VoiceLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::voice::label(self),
            Lang::En => en::voice::label(self),
        }
    }
}

/// Phrase du vocal, avec ses paramètres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceText {
    /// Canal et serveur du vocal actif.
    Place {
        /// Nom du canal.
        channel: String,
        /// Nom du serveur.
        server: String,
    },
    /// Mon nom dans la liste des participants.
    Me(String),
    /// Titre de la colonne des membres en ligne, avec leur nombre (F183).
    OnlineTitle(usize),
    /// Salon vocal où est un membre, ou moi (F180, F183).
    InVoice(String),
    /// Modération : déplacer vers ce canal (F110).
    MoveTo(String),
    /// Canal vocal refusé par le serveur, avec la raison.
    Refused(String),
    /// Le gestionnaire refuse de rejoindre, avec la raison.
    JoinFailed(String),
    /// Chaîne audio en échec, avec la raison.
    AudioFailed(String),
}

impl VoiceText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::voice::text(self),
            Lang::En => en::voice::text(self),
        }
    }
}
