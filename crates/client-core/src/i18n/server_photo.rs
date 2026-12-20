//! Picture of the server (F361 to F366, F377), in French and in English:
//! the dialog of an admin, its refusals and « Retirer la photo ? ». The
//! refusals of a chosen file are those of the profile picture (F297),
//! the GIF one naming the picture of the server.

use super::{Lang, ProfileLabel};

/// Text of the picture of the server, without a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerPhotoLabel {
    /// Entry of the server menu and title of the dialog (F361).
    Title,
    /// Opens the system file picker.
    Choose,
    /// The chosen picture is being prepared.
    Preparing,
    /// What the preview shows.
    PreviewHint,
    /// Sends the previewed picture.
    Save,
    /// The picture is being sent or removed.
    Saving,
    /// Asks « Retirer la photo ? » (F362).
    Remove,
    /// Title of the confirmation (F377).
    ConfirmTitle,
    /// Button of the confirmation that removes (F377).
    ConfirmRemove,
    /// "Hide pictures" is ticked: no preview (F364).
    Hidden,
    /// "Save" greyed: a picture of the server is being sent.
    Busy,
    /// A GIF chosen (F361, F297).
    GifRefused,
    /// A file above 2 MiB (F297).
    TooHeavy,
    /// Unreadable file, or another type (F297).
    NotAnImage,
    /// Image too large to be decoded by the client.
    TooManyPixels,
    /// The picture could not be encoded again.
    NotPrepared,
    /// `server_photo_disabled` (F366).
    Disabled,
    /// `remove_server_photo` without a picture (`not_found`).
    NoPhoto,
    /// `forbidden`: no longer an admin.
    Forbidden,
}

impl ServerPhotoLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        let shared = |label: ProfileLabel| label.text(lang);
        match (self, lang) {
            (Self::Title, Lang::Fr) => "Photo du serveur",
            (Self::Title, Lang::En) => "Server picture",
            (Self::Choose, _) => shared(ProfileLabel::ChoosePhoto),
            (Self::Preparing, _) => shared(ProfileLabel::Preparing),
            (Self::PreviewHint, _) => shared(ProfileLabel::PreviewHint),
            (Self::Save, _) => shared(ProfileLabel::Save),
            (Self::Saving, _) => shared(ProfileLabel::Saving),
            (Self::Remove, Lang::Fr) => "Retirer la photo",
            (Self::Remove, Lang::En) => "Remove the picture",
            (Self::ConfirmTitle, Lang::Fr) => "Retirer la photo ?",
            (Self::ConfirmTitle, Lang::En) => "Remove the picture?",
            (Self::ConfirmRemove, Lang::Fr) => "Retirer",
            (Self::ConfirmRemove, Lang::En) => "Remove",
            (Self::Hidden, Lang::Fr) => "Les photos sont masquées sur cet appareil.",
            (Self::Hidden, Lang::En) => "Pictures are hidden on this device.",
            (Self::Busy, _) => shared(ProfileLabel::PhotoBusy),
            (Self::GifRefused, Lang::Fr) => "Les GIF ne sont pas acceptés comme photo du serveur.",
            (Self::GifRefused, Lang::En) => "GIFs are not accepted as a server picture.",
            (Self::TooHeavy, _) => shared(ProfileLabel::TooHeavy),
            (Self::NotAnImage, _) => shared(ProfileLabel::NotAnImage),
            (Self::TooManyPixels, _) => shared(ProfileLabel::TooManyPixels),
            (Self::NotPrepared, _) => shared(ProfileLabel::NotPrepared),
            (Self::Disabled, Lang::Fr) => "La photo du serveur est désactivée sur ce serveur.",
            (Self::Disabled, Lang::En) => "The server picture is disabled on this server.",
            (Self::NoPhoto, Lang::Fr) => "Ce serveur n'a pas de photo.",
            (Self::NoPhoto, Lang::En) => "This server has no picture.",
            (Self::Forbidden, Lang::Fr) => "Seul un admin change la photo du serveur.",
            (Self::Forbidden, Lang::En) => "Only an admin changes the server picture.",
        }
    }
}

/// Text of the picture of the server, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerPhotoText {
    /// A refusal said in the banner, the dialog closed: its reason.
    NotSaved(String),
}

impl ServerPhotoText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match (self, lang) {
            (Self::NotSaved(reason), Lang::Fr) => {
                format!("Photo du serveur non enregistrée : {reason}")
            }
            (Self::NotSaved(reason), Lang::En) => format!("Server picture not saved: {reason}"),
        }
    }
}
