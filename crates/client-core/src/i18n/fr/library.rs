//! « Vos serveurs », en français.

use crate::app::SortMode;
use crate::i18n::library::{LibraryLabel, LibraryText};

pub(crate) fn label(label: LibraryLabel) -> &'static str {
    match label {
        LibraryLabel::Favorites => "Favoris",
        LibraryLabel::Unfiled => "Sans dossier",
        LibraryLabel::NewFolder => "Nouveau dossier",
        LibraryLabel::DropZone => "Déposez un serveur ici pour créer un dossier",
        LibraryLabel::Sort => "Trier",
        LibraryLabel::SortMode(SortMode::Activity) => "Activité",
        LibraryLabel::SortMode(SortMode::Name) => "Nom",
        LibraryLabel::SortMode(SortMode::Manual) => "Ordre manuel",
        LibraryLabel::AddFavorite => "Ajouter aux favoris",
        LibraryLabel::RemoveFavorite => "Retirer des favoris",
        LibraryLabel::FolderMenu => "Options du dossier",
        LibraryLabel::Rename => "Renommer",
        LibraryLabel::Color => "Couleur",
        LibraryLabel::DeleteFolder => "Supprimer le dossier",
        LibraryLabel::DeleteFolderHint => "Le dossier disparaît, ses serveurs restent.",
        LibraryLabel::UpToDate => "À jour",
        LibraryLabel::FolderNameInvalid => {
            "Le nom du dossier doit faire de 1 à 32 caractères, sur une ligne"
        }
        LibraryLabel::Collapse => "Replier le dossier",
        LibraryLabel::Expand => "Déplier le dossier",
    }
}

pub(crate) fn text(text: LibraryText) -> String {
    match text {
        LibraryText::Summary { servers, folders } => format!(
            "{servers} {} dans {folders} {}. Glissez une carte pour la déplacer.",
            plural(servers, "serveur rangé", "serveurs rangés"),
            plural(folders, "dossier", "dossiers"),
        ),
        LibraryText::Activity {
            unread,
            mentions: 0,
        } => format!("{unread} {}", unread_words(unread)),
        LibraryText::Activity { unread, mentions } => {
            format!("{unread} {} · @ {mentions}", unread_words(unread))
        }
        LibraryText::FolderCount(count) => {
            format!("{count} {}", plural(count, "serveur", "serveurs"))
        }
        LibraryText::InVoice(count) => format!("{count} en vocal"),
    }
}

/// « non lu » ou « non lus ».
fn unread_words(count: u64) -> &'static str {
    if count > 1 { "non lus" } else { "non lu" }
}

/// Singulier pour 0 et 1, comme en français.
fn plural(count: usize, one: &'static str, many: &'static str) -> &'static str {
    if count > 1 { many } else { one }
}
