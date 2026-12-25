//! Erreurs du client affichées à l'utilisateur (F188). En français, le
//! texte est leur message `#[error]`, celui des journaux : il n'est écrit
//! qu'à un seul endroit. En anglais, un `match` par variante. Le détail
//! venu du système (fichier, périphérique, codec, WebRTC) est repris tel
//! quel.

use super::{Lang, WebcamLabel, en};
use crate::app::{AudioPrefsError, InterfacePrefsError, LibraryError};
use crate::audio::AudioError;
use crate::identity::IdentityError;
use crate::invite::InviteError;
use crate::media::{MediaError, UnavailableReason};
use crate::server_list::ServerListError;

/// Erreur du client, telle qu'on l'explique.
#[derive(Debug, Clone, Copy)]
pub(crate) enum ErrorText<'a> {
    /// Lien d'invitation refusé (F105, F106).
    Invite(InviteError),
    /// Chaîne audio (périphérique, codec, traitement).
    Audio(&'a AudioError),
    /// Partage d'écran impossible sur ce système (F129).
    ShareUnavailable(UnavailableReason),
    /// Export ou import de l'identité (F03).
    Identity(&'a IdentityError),
    /// Réglages audio illisibles ou non enregistrés.
    AudioPrefs(&'a AudioPrefsError),
    /// Réglages d'interface non enregistrés (F161, F186).
    InterfacePrefs(&'a InterfacePrefsError),
    /// Liste des serveurs non enregistrée (F05).
    ServerList(&'a ServerListError),
    /// Chaîne de partage d'écran (F117, F120).
    Media(&'a MediaError),
    /// Rangement de « Vos serveurs » non enregistré (F179).
    Library(&'a LibraryError),
}

impl ErrorText<'_> {
    /// Texte dans la langue demandée.
    pub(crate) fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => french(self),
            Lang::En => en::errors::text(self),
        }
    }
}

/// Le message `#[error]` de l'erreur.
fn french(text: &ErrorText<'_>) -> String {
    match text {
        ErrorText::Invite(error) => error.to_string(),
        ErrorText::Audio(error) => error.to_string(),
        ErrorText::ShareUnavailable(reason) => reason.to_string(),
        ErrorText::Identity(error) => error.to_string(),
        ErrorText::AudioPrefs(error) => error.to_string(),
        ErrorText::InterfacePrefs(error) => error.to_string(),
        ErrorText::ServerList(error) => error.to_string(),
        // Shown to the user: in the catalogues, not in the log message.
        ErrorText::Media(MediaError::Camera(error)) => {
            WebcamLabel::from(*error).text(Lang::Fr).to_owned()
        }
        ErrorText::Media(error) => error.to_string(),
        ErrorText::Library(error) => error.to_string(),
    }
}
