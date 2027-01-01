//! Chat : zone d'écriture, envoi, modification, suppression et historique
//! (F10 à F15).

use super::{Lang, en, fr};

/// Texte du chat, avec ses paramètres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatText {
    /// Envoi demandé hors connexion : le brouillon est gardé.
    NotConnected,
    /// Brouillon au-delà de la longueur permise.
    TooLong,
    /// Brouillon avec un caractère de contrôle.
    ControlChar,
    /// Message refusé, avec la raison.
    SendFailed(String),
    /// Modification refusée, avec la raison.
    EditFailed(String),
    /// Suppression refusée, avec la raison.
    DeleteFailed(String),
    /// Removal of a link preview refused, with the reason (F394).
    RemovePreviewFailed(String),
    /// Historique refusé, avec la raison.
    HistoryFailed(String),
    /// Le message en cours de modification a été supprimé.
    EditedMessageDeleted,
    /// Indication de la zone d'écriture pendant une modification.
    EditPlaceholder,
    /// Indication de la zone d'écriture, avec le nom du canal.
    WritePlaceholder(String),
    /// No channel that I see on this server.
    NoChannel,
    /// In place of the composer of a channel where I may not write (F605).
    ReadOnlyChannel,
    /// Why a message, a file or an edit did not leave: the right is gone.
    CannotWrite,
    /// The same for a reaction.
    CannotReact,
    /// En-tête du chat d'un canal vocal (F11).
    VoiceChannelChat,
    /// Lien vers le chat d'un canal vocal, dans la liste des canaux.
    ChatLink,
    /// Chargement de l'historique plus ancien (F32).
    LoadOlder,
    /// Historique en cours de chargement.
    Loading,
    /// Début de l'historique de ce canal.
    ChannelStart(String),
    /// Zone d'écriture hors connexion.
    Offline,
    /// Bandeau de la modification d'un message (F33).
    EditingHint,
    /// Marque d'un message modifié.
    Edited,
    /// Chargement des messages suivants d'un fil placé sur un message
    /// ancien (F32, F214).
    LoadNewer,
    /// Bouton qui ramène le fil au bas, sur les derniers messages (F214).
    BackToLatest,
    /// Saut refusé : le message visé est supprimé ou illisible (F214).
    JumpUnavailable,
}

impl ChatText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::chat::text(self),
            Lang::En => en::chat::text(self),
        }
    }
}
