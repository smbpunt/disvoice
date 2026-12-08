//! Chat, en français.

use disvoice_protocol::MAX_MESSAGE_CHARS;

use crate::i18n::chat::ChatText;

pub(crate) fn text(text: &ChatText) -> String {
    match text {
        ChatText::NotConnected => "Pas connecté : le message attend dans la zone d'écriture".into(),
        ChatText::TooLong => format!("Message trop long : {MAX_MESSAGE_CHARS} caractères au plus"),
        ChatText::ControlChar => "Caractère de contrôle interdit dans le message".to_owned(),
        ChatText::SendFailed(reason) => format!("Message non envoyé : {reason}"),
        ChatText::EditFailed(reason) => format!("Modification impossible : {reason}"),
        ChatText::DeleteFailed(reason) => format!("Suppression impossible : {reason}"),
        ChatText::HistoryFailed(reason) => format!("Historique indisponible : {reason}"),
        ChatText::EditedMessageDeleted => {
            "Le message en cours de modification a été supprimé".into()
        }
        ChatText::EditPlaceholder => "Modifier le message (Échap pour annuler)".to_owned(),
        ChatText::WritePlaceholder(channel) => format!("Écrire dans #{channel}"),
    }
}
