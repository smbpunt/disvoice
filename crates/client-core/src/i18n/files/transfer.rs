//! Sending and downloading files (F236 to F238, F243): composer, download
//! folder, "Files" setting of a channel, reasons of a failed transfer.

use disvoice_protocol::{ErrorCode, QuotaScope};

use super::{FilesText, Lang, size};
use crate::i18n::{CommonLabel, VersionText};

/// Label of the transfers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferLabel {
    /// "Attach" button of the composer (F235).
    Attach,
    /// Stops a send in progress (F237).
    Cancel,
    /// File of a send waiting for its turn.
    Waiting,
    /// File of a send received whole.
    Sent,
    /// Every file received, the message being posted.
    Posting,
    /// Download button (F243).
    Download,
    /// Arrow of a downloaded file's card (F269).
    Reveal,
    /// Title of the download folder setting (F243).
    FolderTitle,
    /// Button choosing another folder.
    FolderChoose,
    /// Button going back to the system's Downloads folder.
    FolderDefault,
    /// No folder known: neither chosen nor found.
    FolderNone,
}

impl TransferLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => self.french(),
            Lang::En => self.english(),
        }
    }

    fn french(self) -> &'static str {
        match self {
            Self::Attach => "Joindre",
            Self::Cancel => "Annuler",
            Self::Waiting => "En attente…",
            Self::Sent => "Envoyé",
            Self::Posting => "Envoi du message…",
            Self::Download => "Télécharger",
            Self::Reveal => "Afficher dans le dossier",
            Self::FolderTitle => "Dossier de téléchargement",
            Self::FolderChoose => "Choisir…",
            Self::FolderDefault => "Par défaut",
            Self::FolderNone => "Aucun dossier",
        }
    }

    fn english(self) -> &'static str {
        match self {
            Self::Attach => "Attach",
            Self::Cancel => "Cancel",
            Self::Waiting => "Waiting…",
            Self::Sent => "Sent",
            Self::Posting => "Posting the message…",
            Self::Download => "Download",
            Self::Reveal => "Show in folder",
            Self::FolderTitle => "Download folder",
            Self::FolderChoose => "Choose…",
            Self::FolderDefault => "Default",
            Self::FolderNone => "No folder",
        }
    }
}

/// "Downloaded: {name}", the name the file was written under (F243).
pub fn downloaded(name: &str, lang: Lang) -> String {
    match lang {
        Lang::Fr => format!("Téléchargé : {name}"),
        Lang::En => format!("Downloaded: {name}"),
    }
}

/// Why a transfer failed, as said to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferWhy {
    /// Refused by the server on the WebSocket, with its reason (F233).
    Refused(ErrorCode),
    /// The server refused the bytes (HTTP status).
    Status(u16),
    /// The connection to the server was lost.
    Lost,
    /// Network failure.
    Network,
    /// A file of this computer could not be read or written.
    Disk,
    /// The download folder does not exist (F243).
    NoFolder,
    /// No free name left in the folder.
    NoFreeName,
    /// The file to send changed since it was attached.
    Changed,
    /// A picture received cannot be shown: damaged, or beyond what its
    /// use decodes (F427).
    Unreadable,
}

impl TransferWhy {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match (self, lang) {
            (Self::Refused(code), lang) => refused(code, lang),
            (Self::Status(404), Lang::Fr) => "fichier introuvable".to_owned(),
            (Self::Status(404), Lang::En) => "file not found".to_owned(),
            (Self::Status(status), Lang::Fr) => format!("refusé par le serveur ({status})"),
            (Self::Status(status), Lang::En) => format!("refused by the server ({status})"),
            (Self::Lost, Lang::Fr) => "connexion au serveur perdue".to_owned(),
            (Self::Lost, Lang::En) => "connection to the server lost".to_owned(),
            (Self::Network, Lang::Fr) => "erreur réseau".to_owned(),
            (Self::Network, Lang::En) => "network error".to_owned(),
            (Self::Disk, Lang::Fr) => "fichier illisible ou impossible à écrire".to_owned(),
            (Self::Disk, Lang::En) => "file unreadable or impossible to write".to_owned(),
            (Self::NoFolder, Lang::Fr) => "le dossier de téléchargement n'existe pas".to_owned(),
            (Self::NoFolder, Lang::En) => "the download folder does not exist".to_owned(),
            (Self::NoFreeName, Lang::Fr) => "aucun nom libre dans le dossier".to_owned(),
            (Self::NoFreeName, Lang::En) => "no free name in the folder".to_owned(),
            (Self::Changed, Lang::Fr) => {
                "le fichier a changé depuis qu'il a été joint, joignez-le à nouveau".to_owned()
            }
            (Self::Changed, Lang::En) => {
                "the file changed since it was attached, attach it again".to_owned()
            }
            (Self::Unreadable, Lang::Fr) => "image illisible".to_owned(),
            (Self::Unreadable, Lang::En) => "unreadable picture".to_owned(),
        }
    }
}

/// Reason of a refusal of the server, the file ones in words (F234, F236,
/// F259), the others named generically.
fn refused(code: &ErrorCode, lang: Lang) -> String {
    let sentence = match code {
        ErrorCode::FilesNotAllowed => FilesText::NotAllowed.text(lang),
        ErrorCode::FileTooLarge { max_bytes } => FilesText::TooLarge(max_bytes.get()).text(lang),
        ErrorCode::StorageQuotaReached { scope } => quota(*scope, lang).to_owned(),
        // F336: the refusal, without any other detail.
        ErrorCode::DirectUnavailable => CommonLabel::DirectUnavailable.text(lang).to_owned(),
        ErrorCode::TooManyUploads => match lang {
            Lang::Fr => "trop d'envois en attente, réessayez dans un instant".to_owned(),
            Lang::En => "too many uploads pending, try again in a moment".to_owned(),
        },
        // A right taken away on the way (F607).
        ErrorCode::Forbidden => match lang {
            Lang::Fr => "vous n'en avez pas le droit".to_owned(),
            Lang::En => "you are not allowed to".to_owned(),
        },
        ErrorCode::UnsupportedRequest => in_sentence(VersionText::UnknownRequest, lang),
        ErrorCode::Unknown => in_sentence(VersionText::UnknownRefusal, lang),
        ErrorCode::UnsupportedVersion { .. }
        | ErrorCode::MalformedMessage
        | ErrorCode::AuthRequired
        | ErrorCode::AlreadyAuthenticated
        | ErrorCode::AuthenticationFailed
        | ErrorCode::WrongPassword
        | ErrorCode::PasswordRequired
        | ErrorCode::NicknameTaken
        | ErrorCode::Banned { .. }
        | ErrorCode::ServerFull
        | ErrorCode::TooManyAttempts { .. }
        | ErrorCode::HandshakeTimeout
        | ErrorCode::NotFound
        | ErrorCode::InvalidState
        | ErrorCode::RoleCycle
        | ErrorCode::ChannelWouldOpen
        | ErrorCode::ConfirmationRequired { .. }
        | ErrorCode::HoldsHiddenChannel
        | ErrorCode::ChannelWouldBeHidden
        | ErrorCode::InvalidAdminToken
        | ErrorCode::ShareLimitReached
        | ErrorCode::WebcamLimitReached
        | ErrorCode::InvalidConfig { .. }
        | ErrorCode::ConfigConflict { .. }
        | ErrorCode::DeletionsNotAllowed
        | ErrorCode::ConfigTooLarge
        | ErrorCode::ReactionLimitReached
        | ErrorCode::PinLimitReached
        | ErrorCode::UnknownUpload
        | ErrorCode::UploadIncomplete
        | ErrorCode::GifLibraryDisabled
        | ErrorCode::NotAGif
        | ErrorCode::TotalQuotaLocked
        | ErrorCode::ProfilePartDisabled
        | ErrorCode::AvatarTooLarge { .. }
        | ErrorCode::NotAnImage
        | ErrorCode::ConversationReadOnly
        | ErrorCode::DirectMessagesDisabled
        | ErrorCode::GroupsDisabled
        | ErrorCode::ConversationFull
        | ErrorCode::ConversationLimitReached
        | ErrorCode::BlockLimitReached
        | ErrorCode::ServerPhotoDisabled
        | ErrorCode::InvalidTheme
        | ErrorCode::BackgroundTooLarge
        | ErrorCode::Internal => {
            return match lang {
                Lang::Fr => format!("refusé par le serveur ({})", code_name(code)),
                Lang::En => format!("refused by the server ({})", code_name(code)),
            };
        }
    };
    sentence.trim_end_matches('.').to_owned()
}

/// A text of its own, put inside a sentence: « n'est pas parti : ce… ».
fn in_sentence(text: VersionText, lang: Lang) -> String {
    let text = text.text(lang);
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(letters).collect()
    })
}

/// Texts of F259, word for word; a quota this version does not know is only
/// said full.
fn quota(scope: QuotaScope, lang: Lang) -> &'static str {
    match (scope, lang) {
        (QuotaScope::Unknown, Lang::Fr) => "Il n'y a plus de place pour ce fichier sur ce serveur.",
        (QuotaScope::Unknown, Lang::En) => "There is no more room for this file on this server.",
        (QuotaScope::Server, Lang::Fr) => "Le serveur n'a plus de place pour les fichiers.",
        (QuotaScope::Server, Lang::En) => "The server has no more room for files.",
        (QuotaScope::Member, Lang::Fr) => {
            "Vous avez atteint votre quota de fichiers sur ce serveur."
        }
        (QuotaScope::Member, Lang::En) => "You have reached your file quota on this server.",
    }
}

/// The protocol's name of a code (`invalid_state`…), for the codes a
/// file transfer does not expect.
fn code_name(code: &ErrorCode) -> String {
    serde_json::to_value(code)
        .ok()
        .and_then(|value| {
            value
                .get("code")
                .and_then(|code| code.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "?".to_owned())
}

/// Outcome of a transfer, said in the banner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferText {
    /// A send failed: its message came back into the composer (F237).
    SendFailed {
        /// Name of the file not sent.
        name: String,
        /// Why.
        why: TransferWhy,
    },
    /// A send was refused when posting the message.
    PostFailed(TransferWhy),
    /// Sending while a file is still being prepared.
    StillPreparing,
    /// Removing the last file of a message without text (F238).
    LastFile,
    /// A download failed (F243).
    DownloadFailed {
        /// Name of the file not downloaded.
        name: String,
        /// Why.
        why: TransferWhy,
    },
    /// No download folder: neither chosen nor found (F243).
    NoFolder,
}

impl TransferText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => self.french(),
            Lang::En => self.english(),
        }
    }

    fn french(&self) -> String {
        let lang = Lang::Fr;
        match self {
            Self::SendFailed { name, why } => format!(
                "« {name} » n'est pas parti : {}. Le message est revenu dans la saisie.",
                why.text(lang)
            ),
            Self::PostFailed(why) => format!(
                "Message non envoyé : {}. Il est revenu dans la saisie.",
                why.text(lang)
            ),
            Self::StillPreparing => "Un fichier est encore en préparation.".to_owned(),
            Self::LastFile => "On ne peut pas retirer le dernier fichier d'un message sans texte : écrivez un texte ou supprimez le message.".to_owned(),
            Self::DownloadFailed { name, why } => {
                format!("« {name} » n'est pas téléchargé : {}.", why.text(lang))
            }
            Self::NoFolder => "Aucun dossier de téléchargement : choisissez-en un dans Réglages, Apparence.".to_owned(),
        }
    }

    fn english(&self) -> String {
        let lang = Lang::En;
        match self {
            Self::SendFailed { name, why } => format!(
                "“{name}” was not sent: {}. The message is back in the composer.",
                why.text(lang)
            ),
            Self::PostFailed(why) => format!(
                "Message not sent: {}. It is back in the composer.",
                why.text(lang)
            ),
            Self::StillPreparing => "A file is still being prepared.".to_owned(),
            Self::LastFile => "The last file of a message without text cannot be removed: write a text or delete the message.".to_owned(),
            Self::DownloadFailed { name, why } => {
                format!("“{name}” was not downloaded: {}.", why.text(lang))
            }
            Self::NoFolder => {
                "No download folder: choose one in Settings, Appearance.".to_owned()
            }
        }
    }
}

/// Progress of a transfer: « 1,5 Mo / 10 Mo ».
pub fn progress(done: u64, total: u64, lang: Lang) -> String {
    format!("{} / {}", size(done, lang), size(total, lang))
}

#[cfg(test)]
mod tests;
