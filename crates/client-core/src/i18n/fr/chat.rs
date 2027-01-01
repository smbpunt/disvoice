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
        ChatText::RemovePreviewFailed(reason) => {
            format!("Retrait de l'aperçu impossible : {reason}")
        }
        ChatText::HistoryFailed(reason) => format!("Historique indisponible : {reason}"),
        ChatText::EditedMessageDeleted => {
            "Le message en cours de modification a été supprimé".into()
        }
        ChatText::EditPlaceholder => "Modifier le message (Échap pour annuler)".to_owned(),
        ChatText::WritePlaceholder(channel) => format!("Écrire dans #{channel}"),
        ChatText::NoChannel => "Aucun canal ne vous est ouvert pour l'instant.".to_owned(),
        ChatText::ReadOnlyChannel => "Vous ne pouvez pas écrire dans ce canal.".to_owned(),
        ChatText::CannotWrite => "Vous ne pouvez pas écrire ici".to_owned(),
        ChatText::CannotReact => "Vous ne pouvez pas réagir ici".to_owned(),
        ChatText::VoiceChannelChat => "Chat du canal vocal".to_owned(),
        ChatText::ChatLink => "chat".to_owned(),
        ChatText::LoadOlder => "Charger les messages précédents".to_owned(),
        ChatText::Loading => "Chargement…".to_owned(),
        ChatText::ChannelStart(channel) => format!("Début du canal {channel}"),
        ChatText::Offline => "Pas connecté : écriture impossible pour l'instant".to_owned(),
        ChatText::EditingHint => {
            "Modification d'un message — Entrée pour enregistrer, Échap pour annuler".to_owned()
        }
        ChatText::Edited => "(modifié)".to_owned(),
        ChatText::LoadNewer => "Charger les messages suivants".to_owned(),
        ChatText::BackToLatest => "Revenir aux derniers messages".to_owned(),
        ChatText::JumpUnavailable => "Ce message n'est plus disponible.".to_owned(),
    }
}
