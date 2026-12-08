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
    /// Historique refusé, avec la raison.
    HistoryFailed(String),
    /// Le message en cours de modification a été supprimé.
    EditedMessageDeleted,
    /// Indication de la zone d'écriture pendant une modification.
    EditPlaceholder,
    /// Indication de la zone d'écriture, avec le nom du canal.
    WritePlaceholder(String),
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
