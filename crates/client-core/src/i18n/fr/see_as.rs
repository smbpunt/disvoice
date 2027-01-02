//! « Voir comme », en français.

use disvoice_protocol::ChannelAction;

use crate::i18n::see_as::{SeeAsLabel, SeeAsPlace, SeeAsReason, SeeAsText, one_of};

pub(crate) fn label(label: SeeAsLabel) -> &'static str {
    match label {
        SeeAsLabel::Title => "Voir comme",
        SeeAsLabel::Hint => "Rien n'est changé, et personne n'en est averti.",
        SeeAsLabel::Back => "Retour à la liste",
        SeeAsLabel::Channel => "Canal",
        SeeAsLabel::Subject => "Rôle ou membre",
        SeeAsLabel::SomeMember => "un membre",
        SeeAsLabel::Reading => "Lecture des droits…",
        SeeAsLabel::Yes => "Oui",
        SeeAsLabel::No => "Non",
        SeeAsLabel::Action(action) => self::action(action),
    }
}

pub(super) fn action(action: ChannelAction) -> &'static str {
    match action {
        ChannelAction::View => "Voir et rejoindre",
        ChannelAction::Write => "Écrire",
        ChannelAction::React => "Réagir",
        ChannelAction::SendFiles => "Envoyer des fichiers",
        ChannelAction::MentionEveryone => "Mentionner tout le monde",
        ChannelAction::Speak => "Parler",
        ChannelAction::Share => "Partager son écran",
        ChannelAction::Webcam => "Allumer sa webcam",
        ChannelAction::Launch => "Lancer une musique ou une vidéo",
        ChannelAction::Control => "Contrôler celle des autres",
    }
}

pub(crate) fn text(text: &SeeAsText) -> String {
    match text {
        SeeAsText::Role(name) => format!("Rôle : {name}"),
        SeeAsText::Failed(reason) => format!("Les droits n'ont pas pu être lus : {reason}"),
    }
}

pub(crate) fn reason(reason: &SeeAsReason) -> String {
    match reason {
        SeeAsReason::Admin => "Un admin peut tout.".to_owned(),
        SeeAsReason::Thanks(role, from) => format!("Grâce à {role}, {}.", place(from)),
        SeeAsReason::Moved => "Un modérateur l'a déplacé dans ce vocal.".to_owned(),
        SeeAsReason::Needs(roles, from) => match roles.as_slice() {
            [] => format!("Admin seulement, {}.", place(from)),
            roles => format!("Il faut {}, {}.", one_of(roles, "ou"), place(from)),
        },
        SeeAsReason::Unseen(roles, from) => match roles.as_slice() {
            [] => format!("Ne voit pas le canal : admin seulement, {}.", place(from)),
            roles => {
                let roles = one_of(roles, "ou");
                format!("Ne voit pas le canal : il faut {roles}, {}.", place(from))
            }
        },
        SeeAsReason::Unknown => {
            "Pour une raison que votre version de Disvoice ne connaît pas.".to_owned()
        }
        SeeAsReason::SwitchedOff => {
            "La musique et les vidéos sont coupées sur tout le serveur.".to_owned()
        }
    }
}

fn place(place: &SeeAsPlace) -> String {
    match place {
        SeeAsPlace::Server => "réglé pour tout le serveur".to_owned(),
        SeeAsPlace::Category(Some(name)) => format!("réglé dans la catégorie {name}"),
        SeeAsPlace::Category(None) => "réglé dans sa catégorie".to_owned(),
        SeeAsPlace::Channel => "réglé dans ce canal".to_owned(),
    }
}
