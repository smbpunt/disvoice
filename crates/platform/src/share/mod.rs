//! Partage d'écran propre au système (F117, F121, F122, F129) : sélecteur,
//! capture de l'image et du son, encodeur et décodeur H.264. Ce module ne
//! rend que des implémentations des traits de
//! [`disvoice_client_core::media`] ; la chaîne elle-même (rythme, débit,
//! session) vit dans `client-core`.
//!
//! Un dossier par système (`macos/`, `windows/`) et une implémentation
//! « indisponible » pour les autres ([`unavailable`]), choisie par `#[cfg]`.
//! Regarder un partage (décodeur) ne dépend pas de [`support`] : il reste
//! possible là où partager ne l'est pas.

// COPIE PROVISOIRE (worktree T30) du `share/mod.rs` écrit par T29 : à la
// fusion, garder celui de T29 et n'y ajouter que les lignes marquées
// « Jonction T30 ». Ici, sans le module `macos` de T29, macOS prend
// l'implémentation indisponible.
// Compilée aussi en test partout, pour vérifier qu'elle ne panique pas.
#[cfg(any(test, not(windows)))]
mod unavailable;
// Jonction T30 : compilé aussi en test partout, pour que ses règles pures
// (sans appel au système) se vérifient sur tout poste de développement.
#[cfg(any(windows, test))]
mod windows;

#[cfg(not(windows))]
use unavailable as imp;
// Jonction T30.
#[cfg(windows)]
use self::windows as imp;
// Jonction T30 : sélecteur dessiné par le client sous Windows.
#[cfg(windows)]
pub use self::windows::{SourceChoice, SourceEntry, open, sources};

use disvoice_client_core::media::{
    MediaError, ScreenSource, ShareAudioSource, VideoDecoder, VideoEncoder,
};

/// Le partage d'écran est-il possible sur ce système ?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareSupport {
    /// Partager est possible : le bouton « Partager » est proposé.
    Available,
    /// Partager est impossible : le bouton est signalé indisponible (F129).
    Unavailable(UnavailableReason),
}

/// Pourquoi le partage est indisponible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnavailableReason {
    /// Le système est trop ancien ; `minimum` est la première version qui
    /// convient, telle qu'on l'affiche (par exemple « macOS 14 »).
    SystemTooOld {
        /// Version minimale, en clair.
        minimum: &'static str,
    },
    /// Ce système n'a pas d'implémentation (Linux en V1.2).
    NotSupported,
}

impl std::fmt::Display for UnavailableReason {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SystemTooOld { minimum } => write!(formatter, "il faut {minimum} ou plus"),
            Self::NotSupported => formatter.write_str("non pris en charge sur ce système"),
        }
    }
}

/// Erreur d'une fabrique du partage.
#[derive(Debug, thiserror::Error)]
pub enum ShareError {
    /// Fonction indisponible sur ce système.
    #[error("partage indisponible : {0}")]
    Unavailable(UnavailableReason),
    /// L'utilisateur a fermé le sélecteur sans rien choisir.
    #[error("aucune source choisie")]
    Cancelled,
    /// Le système a refusé ou échoué (autorisation, sélecteur, codec).
    #[error("{0}")]
    System(String),
}

impl From<ShareError> for MediaError {
    fn from(error: ShareError) -> Self {
        match error {
            ShareError::System(message) => MediaError::Codec(message),
            other => MediaError::Unavailable(other.to_string()),
        }
    }
}

/// Source choisie dans le sélecteur : l'image, et le son s'il peut être
/// capturé (F122).
pub struct PickedShare {
    /// Écran ou fenêtre choisi.
    pub video: Box<dyn ScreenSource>,
    /// Son de l'écran (sans Disvoice) ou de l'application de la fenêtre ;
    /// `None` : le partage part sans son.
    pub audio: Option<Box<dyn ShareAudioSource>>,
}

impl std::fmt::Debug for PickedShare {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PickedShare")
            .field("video", &self.video.kind())
            .field("audio", &self.audio.is_some())
            .finish()
    }
}

/// Rappel du sélecteur, appelé une fois, depuis un fil du système.
pub type PickDone = Box<dyn FnOnce(Result<PickedShare, ShareError>) + Send>;

/// Partager est-il possible sur ce système ? (F129)
pub fn support() -> ShareSupport {
    imp::support()
}

/// Ouvre le sélecteur du système (écran ou fenêtre) ; rend la main
/// aussitôt, `done` reçoit le choix, [`ShareError::Cancelled`] si
/// l'utilisateur ferme le sélecteur, ou [`ShareError::Unavailable`] si
/// [`support`] ne rend pas [`ShareSupport::Available`].
pub fn pick(done: PickDone) {
    imp::pick(done);
}

/// Encodeur H.264 du système (Annex B, sans image B, profil `42e01f`).
pub fn video_encoder() -> Result<Box<dyn VideoEncoder>, ShareError> {
    imp::video_encoder()
}

/// Décodeur H.264 du système (Annex B → NV12). Ne dépend pas de
/// [`support`] : regarder marche partout où le décodeur existe.
pub fn video_decoder() -> Result<Box<dyn VideoDecoder>, ShareError> {
    imp::video_decoder()
}
