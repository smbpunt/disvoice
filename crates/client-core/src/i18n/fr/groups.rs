//! Groupes, choix des membres, « écrit… » et « Vu », en français (F318 à
//! F321, F327, F328, F331, mot pour mot).

use crate::i18n::groups::{GroupLabel, GroupText};

pub(crate) fn label(label: GroupLabel) -> &'static str {
    match label {
        GroupLabel::NewConversation => "Nouvelle conversation",
        GroupLabel::AddTitle => "Ajouter au groupe",
        GroupLabel::NotEncrypted => {
            "Les messages privés ne sont pas chiffrés de bout en bout : la personne qui héberge le serveur peut les lire sur son disque."
        }
        GroupLabel::SearchPlaceholder => "Rechercher un membre",
        GroupLabel::NoMatch => "Aucun membre trouvé.",
        GroupLabel::Searching => "Recherche…",
        GroupLabel::NobodyOnline => "Personne d'autre n'est en ligne : cherchez un pseudo.",
        GroupLabel::GroupFull => "Un groupe compte 10 participants au plus.",
        GroupLabel::Write => "Écrire",
        GroupLabel::CreateGroup => "Créer le groupe",
        GroupLabel::Add => "Ajouter",
        GroupLabel::RemoveFromGroup => "Retirer du groupe",
        GroupLabel::Remove => "Retirer",
        GroupLabel::Rename => "Renommer",
        GroupLabel::NameTitle => "Nom du groupe",
        GroupLabel::NamePlaceholder => "Sans nom",
        GroupLabel::NameInvalid => "Le nom tient sur une ligne, sans caractère spécial.",
        GroupLabel::Leave => "Quitter le groupe",
        GroupLabel::LeaveQuestion => "Quitter ce groupe ?",
        GroupLabel::LeaveConfirm => "Quitter",
        GroupLabel::Seen => "Vu",
        GroupLabel::ManagerOnly => "Action réservée à la personne qui gère le groupe.",
    }
}

pub(crate) fn text(text: &GroupText) -> String {
    match text {
        GroupText::Joined(nickname) => format!("{nickname} a rejoint le groupe."),
        GroupText::Left(nickname) => format!("{nickname} a quitté le groupe."),
        GroupText::Removed(nickname) => format!("{nickname} a été retiré du groupe."),
        GroupText::Renamed(name) => format!("Le groupe s'appelle maintenant {name}."),
        GroupText::RemoveQuestion(nickname) => format!("Retirer {nickname} du groupe ?"),
        GroupText::AuthorPrefix(nickname) => format!("{nickname} : "),
        GroupText::Typing(writers) => match writers.as_slice() {
            [one] => format!("{one} écrit…"),
            [first, second] => format!("{first} et {second} écrivent…"),
            _ => "Plusieurs personnes écrivent…".to_owned(),
        },
        GroupText::SeenBy(readers, more) => {
            let names = readers.join(", ");
            match more {
                0 => format!("Vu par {names}"),
                1 => format!("Vu par {names} et 1 autre"),
                more => format!("Vu par {names} et {more} autres"),
            }
        }
    }
}
