//! GIF library of the server (F250 to F252): the "GIF" tab of the emoji
//! picker and the "GIF" tab of the admin menu, in French and in English.

use disvoice_protocol::ErrorCode;

use super::{Lang, TransferWhy};

/// Label of the GIF library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GifLabel {
    /// Tab of the emoji picker and of the admin menu.
    Tab,
    /// Prompt of the search, on the "GIF" tab.
    Search,
    /// Empty library (F250).
    Empty,
    /// Search without a GIF, in the picker.
    NoResult,
    /// The same, in the admin menu (F588).
    NoMatch,
    /// Tooltip of the cross that empties the search (F588).
    ClearSearch,
    /// A page on its way.
    Loading,
    /// Next page.
    More,
    /// The page was refused or lost.
    Retry,
    /// A thumbnail that could not be fetched.
    Unavailable,
    /// "Import GIFs…" of the admin menu (F251).
    Import,
    /// Renames a GIF.
    Rename,
    /// Tooltip of the trash of a GIF: what is lost, and what stays (F588).
    RemoveHint,
    /// The library is enabled; the button disables it (F252).
    Enabled,
    /// The library is disabled; the button enables it.
    Disabled,
    /// Disables the library.
    Disable,
    /// Enables the library.
    Enable,
    /// Admin menu, library disabled: its content cannot be listed.
    DisabledHint,
    /// Tooltip of the cross that forgets the finished imports (F571).
    ClearImports,
}

impl GifLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => french(self),
            Lang::En => english(self),
        }
    }
}

fn french(label: GifLabel) -> &'static str {
    match label {
        GifLabel::Tab => "GIF",
        GifLabel::Search => "Rechercher un GIF",
        GifLabel::Empty => "Aucun GIF pour l'instant.",
        GifLabel::NoResult => "Aucun GIF trouvé.",
        GifLabel::NoMatch => "Aucun GIF ne correspond.",
        GifLabel::ClearSearch => "Vider la recherche",
        GifLabel::Loading => "Chargement…",
        GifLabel::More => "Voir plus",
        GifLabel::Retry => "Réessayer",
        GifLabel::Unavailable => "GIF indisponible",
        GifLabel::Import => "Importer des GIF…",
        GifLabel::Rename => "Renommer",
        GifLabel::RemoveHint => {
            "Supprimer le GIF de la banque ; les messages déjà envoyés le gardent"
        }
        GifLabel::Enabled => "Banque de GIF activée",
        GifLabel::Disabled => "Banque de GIF désactivée",
        GifLabel::Disable => "Désactiver",
        GifLabel::Enable => "Activer",
        GifLabel::DisabledHint => {
            "Désactivée, la banque garde son contenu, mais rien n'y entre et l'onglet « GIF » \
             n'apparaît plus."
        }
        GifLabel::ClearImports => "Effacer les résultats d'import",
    }
}

fn english(label: GifLabel) -> &'static str {
    match label {
        GifLabel::Tab => "GIF",
        GifLabel::Search => "Search GIFs",
        GifLabel::Empty => "No GIFs yet.",
        GifLabel::NoResult => "No GIFs found.",
        GifLabel::NoMatch => "No GIFs match.",
        GifLabel::ClearSearch => "Clear the search",
        GifLabel::Loading => "Loading…",
        GifLabel::More => "See more",
        GifLabel::Retry => "Retry",
        GifLabel::Unavailable => "GIF unavailable",
        GifLabel::Import => "Import GIFs…",
        GifLabel::Rename => "Rename",
        GifLabel::RemoveHint => "Delete the GIF from the library; messages already sent keep it",
        GifLabel::Enabled => "GIF library enabled",
        GifLabel::Disabled => "GIF library disabled",
        GifLabel::Disable => "Disable",
        GifLabel::Enable => "Enable",
        GifLabel::DisabledHint => {
            "Disabled, the library keeps its content, but nothing enters it and the “GIF” tab \
             no longer shows."
        }
        GifLabel::ClearImports => "Clear the import results",
    }
}

/// Sentence of the GIF library, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GifText {
    /// A page of GIFs refused or lost.
    LoadFailed(TransferWhy),
    /// A GIF not sent (F250).
    SendFailed(TransferWhy),
    /// A file being imported (F251).
    Importing(String),
    /// A file imported.
    Imported(String),
    /// A file not imported, with the reason.
    ImportFailed {
        /// Name of the file.
        name: String,
        /// Why it was refused.
        why: TransferWhy,
    },
    /// A file the client could not prepare: nothing was sent.
    Unprepared {
        /// Name of the file.
        name: String,
        /// Why.
        why: ImportUnprepared,
    },
    /// A GIF not renamed.
    RenameFailed(TransferWhy),
    /// A GIF not removed.
    RemoveFailed(TransferWhy),
    /// The library not enabled or disabled.
    SetFailed(TransferWhy),
    /// A name that cannot be a GIF's (1 to 64 characters, one line).
    BadName,
}

impl GifText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        let fr = lang == Lang::Fr;
        match self {
            Self::LoadFailed(why) if fr => format!("GIF non chargés : {}.", reason(why, lang)),
            Self::LoadFailed(why) => format!("GIFs not loaded: {}.", reason(why, lang)),
            Self::SendFailed(why) if fr => format!("GIF non envoyé : {}.", reason(why, lang)),
            Self::SendFailed(why) => format!("GIF not sent: {}.", reason(why, lang)),
            Self::Importing(name) if fr => format!("{name} : import en cours…"),
            Self::Importing(name) => format!("{name}: importing…"),
            Self::Imported(name) if fr => format!("{name} : importé."),
            Self::Imported(name) => format!("{name}: imported."),
            Self::ImportFailed { name, why } if fr => {
                format!("{name} : non importé, {}.", reason(why, lang))
            }
            Self::ImportFailed { name, why } => {
                format!("{name}: not imported, {}.", reason(why, lang))
            }
            Self::Unprepared { name, why } if fr => {
                format!("{name} : non importé, {}.", unprepared(*why, lang))
            }
            Self::Unprepared { name, why } => {
                format!("{name}: not imported, {}.", unprepared(*why, lang))
            }
            Self::RenameFailed(why) if fr => format!("GIF non renommé : {}.", reason(why, lang)),
            Self::RenameFailed(why) => format!("GIF not renamed: {}.", reason(why, lang)),
            Self::RemoveFailed(why) if fr => format!("GIF non supprimé : {}.", reason(why, lang)),
            Self::RemoveFailed(why) => format!("GIF not deleted: {}.", reason(why, lang)),
            Self::SetFailed(why) if fr => {
                format!("Réglage de la banque refusé : {}.", reason(why, lang))
            }
            Self::SetFailed(why) => format!("Library setting refused: {}.", reason(why, lang)),
            Self::BadName if fr => "Un nom de GIF fait 1 à 64 caractères, sur une ligne.".into(),
            Self::BadName => "A GIF name has 1 to 64 characters, on one line.".into(),
        }
    }
}

/// Why the client could not prepare a file to import (F251).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportUnprepared {
    /// The system could not read it.
    Unreadable,
    /// Empty file.
    Empty,
    /// Above what the protocol describes.
    TooLarge,
    /// A picture too large to be read or decoded.
    ImageTooLarge,
    /// A picture whose thumbnail or announced sides cannot be made.
    ImageNotPrepared,
}

fn unprepared(why: ImportUnprepared, lang: Lang) -> &'static str {
    let fr = lang == Lang::Fr;
    match why {
        ImportUnprepared::Unreadable if fr => "fichier illisible",
        ImportUnprepared::Unreadable => "file unreadable",
        ImportUnprepared::Empty if fr => "fichier vide",
        ImportUnprepared::Empty => "empty file",
        ImportUnprepared::TooLarge if fr => "fichier trop gros",
        ImportUnprepared::TooLarge => "file too large",
        ImportUnprepared::ImageTooLarge if fr => "image trop grande pour être préparée",
        ImportUnprepared::ImageTooLarge => "picture too large to be prepared",
        ImportUnprepared::ImageNotPrepared if fr => "image impossible à préparer",
        ImportUnprepared::ImageNotPrepared => "picture that cannot be prepared",
    }
}

/// Reason of a failure: the GIF refusals in words, the others as for
/// any file.
fn reason(why: &TransferWhy, lang: Lang) -> String {
    let fr = lang == Lang::Fr;
    match why {
        TransferWhy::Refused(ErrorCode::NotAGif) if fr => "ce n'est pas un GIF".into(),
        TransferWhy::Refused(ErrorCode::NotAGif) => "this is not a GIF".into(),
        TransferWhy::Refused(ErrorCode::GifLibraryDisabled) if fr => {
            "la banque de GIF est désactivée".into()
        }
        TransferWhy::Refused(ErrorCode::GifLibraryDisabled) => "the GIF library is disabled".into(),
        TransferWhy::Refused(ErrorCode::NotFound) if fr => {
            "ce GIF n'est plus dans la banque".into()
        }
        TransferWhy::Refused(ErrorCode::NotFound) => "this GIF is no longer in the library".into(),
        // Every other reason (some forty codes and the local ones) reads
        // as for any file: nothing GIF-specific to forget here.
        other => other.text(lang),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F250: the text of the specification, word for word, and its
    /// translation.
    #[test]
    fn spec_texts_are_kept_word_for_word() {
        assert_eq!(GifLabel::Empty.text(Lang::Fr), "Aucun GIF pour l'instant.");
        assert_eq!(GifLabel::Empty.text(Lang::En), "No GIFs yet.");
        assert_eq!(GifLabel::Tab.text(Lang::Fr), "GIF");
    }

    /// A false GIF says why it was refused, in both languages (F251).
    #[test]
    fn a_false_gif_says_why() {
        let failed = GifText::ImportFailed {
            name: "chat.gif".into(),
            why: TransferWhy::Refused(ErrorCode::NotAGif),
        };
        assert_eq!(
            failed.text(Lang::Fr),
            "chat.gif : non importé, ce n'est pas un GIF."
        );
        assert_eq!(
            failed.text(Lang::En),
            "chat.gif: not imported, this is not a GIF."
        );
    }
}
