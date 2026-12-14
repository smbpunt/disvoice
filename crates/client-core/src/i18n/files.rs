//! Files attached to a draft (F234, F235): refusals and sizes, in French
//! and in English; their transfers in [`transfer`]. Both languages live
//! here so that the file tasks of the V1.6 only meet on `i18n/mod.rs`.

mod pictures;
mod transfer;

use super::Lang;
pub use pictures::{PictureLabel, position};
pub use transfer::{TransferLabel, TransferText, TransferWhy, downloaded, progress};

/// Label of the files attached to a draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilesLabel {
    /// File being read and prepared.
    Preparing,
    /// Button removing a file from the draft (F235).
    Remove,
}

impl FilesLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Preparing, Lang::Fr) => "Préparation…",
            (Self::Preparing, Lang::En) => "Preparing…",
            (Self::Remove, Lang::Fr) => "Retirer",
            (Self::Remove, Lang::En) => "Remove",
        }
    }
}

/// Why a file is not attached, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilesText {
    /// Above the maximum size, in bytes (F234).
    TooLarge(u64),
    /// Sixth file of a message (F234).
    TooMany,
    /// Empty file (F234).
    Empty,
    /// File already attached.
    Duplicate,
    /// Files not allowed in this channel for me (F236).
    NotAllowed,
    /// File attached while a message is being edited (F238).
    WhileEditing,
    /// File the system could not read, with its name.
    Unreadable(String),
    /// Image too large to be prepared, with its name (F239).
    ImageTooLarge(String),
    /// Image that could not be prepared, with its name (F239).
    ImageNotPrepared(String),
}

impl FilesText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => self.french(),
            Lang::En => self.english(),
        }
    }

    fn french(&self) -> String {
        match self {
            Self::TooLarge(max) => {
                format!(
                    "Fichier trop volumineux (maximum {}).",
                    size(*max, Lang::Fr)
                )
            }
            Self::TooMany => "5 fichiers au plus par message.".to_owned(),
            Self::Empty => "Fichier vide : il n'est pas joint.".to_owned(),
            Self::Duplicate => "Ce fichier est déjà joint.".to_owned(),
            Self::NotAllowed => "Ce canal n'accepte pas les fichiers.".to_owned(),
            Self::WhileEditing => {
                "On ne peut pas ajouter de fichier en modifiant un message.".to_owned()
            }
            Self::Unreadable(name) => format!("Impossible de lire « {name} »."),
            Self::ImageTooLarge(name) => {
                format!("Image trop grande pour être préparée : « {name} » n'est pas jointe.")
            }
            Self::ImageNotPrepared(name) => {
                format!("Impossible de préparer l'image « {name} » : elle n'est pas jointe.")
            }
        }
    }

    fn english(&self) -> String {
        match self {
            Self::TooLarge(max) => format!("File too large (maximum {}).", size(*max, Lang::En)),
            Self::TooMany => "5 files at most per message.".to_owned(),
            Self::Empty => "Empty file: it is not attached.".to_owned(),
            Self::Duplicate => "This file is already attached.".to_owned(),
            Self::NotAllowed => "This channel does not accept files.".to_owned(),
            Self::WhileEditing => "Files cannot be added while editing a message.".to_owned(),
            Self::Unreadable(name) => format!("Cannot read “{name}”."),
            Self::ImageTooLarge(name) => {
                format!("Image too large to be prepared: “{name}” is not attached.")
            }
            Self::ImageNotPrepared(name) => {
                format!("The image “{name}” could not be prepared: it is not attached.")
            }
        }
    }
}

/// Size of a file: « 10 Mo », « 1,5 Mo », « 812 Ko », « 12 o » in French,
/// "10 MB", "1.5 MB", "812 KB", "12 B" in English; units of 1,024.
pub fn size(bytes: u64, lang: Lang) -> String {
    const UNITS_FR: [&str; 4] = ["o", "Ko", "Mo", "Go"];
    const UNITS_EN: [&str; 4] = ["B", "KB", "MB", "GB"];
    let units = match lang {
        Lang::Fr => UNITS_FR,
        Lang::En => UNITS_EN,
    };
    const STEPS: [u128; 4] = [1, 1 << 10, 1 << 20, 1 << 30];
    let bytes = u128::from(bytes);
    let mut unit = STEPS.iter().rposition(|step| bytes >= *step).unwrap_or(0);
    // Rounded up to 1,024 of a unit: the next unit ("1 Mo", not "1024 Ko").
    if unit + 1 < STEPS.len() && (bytes + STEPS[unit] / 2) / STEPS[unit] >= 1024 {
        unit += 1;
    }
    let scale = STEPS[unit];
    let tenths = (bytes * 10 + scale / 2) / scale;
    let separator = match lang {
        Lang::Fr => ",",
        Lang::En => ".",
    };
    if tenths.is_multiple_of(10) || tenths >= 100 {
        format!("{} {}", (bytes + scale / 2) / scale, units[unit])
    } else {
        format!("{}{separator}{} {}", tenths / 10, tenths % 10, units[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F234: the texts of the specification, word for word.
    #[test]
    fn spec_texts_are_kept_word_for_word() {
        let ten_mib = 10 * 1024 * 1024;
        assert_eq!(
            FilesText::TooLarge(ten_mib).text(Lang::Fr),
            "Fichier trop volumineux (maximum 10 Mo)."
        );
        assert_eq!(
            FilesText::TooMany.text(Lang::Fr),
            "5 fichiers au plus par message."
        );
        assert_eq!(
            FilesText::TooLarge(ten_mib).text(Lang::En),
            "File too large (maximum 10 MB)."
        );
    }

    #[test]
    fn sizes_read_like_people_write_them() {
        assert_eq!(size(12, Lang::Fr), "12 o");
        assert_eq!(size(1023, Lang::En), "1023 B");
        assert_eq!(size(1024, Lang::Fr), "1 Ko");
        assert_eq!(size(1_048_575, Lang::Fr), "1 Mo");
        assert_eq!(size(1_048_063, Lang::Fr), "1023 Ko");
        assert_eq!(size(1_048_064, Lang::Fr), "1 Mo");
        assert_eq!(size(1023, Lang::En), "1023 B");
        assert_eq!(size(1_073_217_535, Lang::En), "1023 MB");
        assert_eq!(size(1_048_576, Lang::En), "1 MB");
        assert_eq!(size(1_073_741_823, Lang::Fr), "1 Go");
        assert_eq!(size(1536, Lang::Fr), "1,5 Ko");
        assert_eq!(size(1536, Lang::En), "1.5 KB");
        assert_eq!(size(812 * 1024, Lang::Fr), "812 Ko");
        assert_eq!(size(1024 * 1024 * 1024, Lang::En), "1 GB");
        assert_eq!(size(5 * 1024 * 1024 * 1024 * 1024, Lang::En), "5120 GB");
    }
}
