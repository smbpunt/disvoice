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

#[cfg(target_os = "macos")]
mod macos;
// Compilée aussi en test partout, pour vérifier qu'elle ne panique pas.
#[cfg(any(test, not(any(target_os = "macos", windows))))]
mod unavailable;
// Compilé aussi en test partout, pour que ses règles pures (sans appel au
// système) se vérifient sur tout poste de développement.
#[cfg(any(windows, test))]
mod windows;

#[cfg(windows)]
use self::windows as imp;
#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(not(any(target_os = "macos", windows)))]
use unavailable as imp;
// Sélecteur dessiné par le client sous Windows (voir `windows`).
#[cfg(windows)]
pub use self::windows::{SourceChoice, SourceEntry, open, sources};

mod system;

use disvoice_client_core::media::{MediaError, PickError, VideoDecoder, VideoEncoder};
/// Disponibilité du partage (F129) et source choisie, au contrat de
/// `client-core`.
pub use disvoice_client_core::media::{PickedShare, ShareSupport, UnavailableReason};
pub use system::SystemShare;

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

impl From<ShareError> for PickError {
    fn from(error: ShareError) -> Self {
        match error {
            ShareError::Unavailable(reason) => PickError::Unavailable(reason),
            ShareError::Cancelled => PickError::Cancelled,
            ShareError::System(message) => PickError::Failed(message),
        }
    }
}

impl From<ShareError> for MediaError {
    fn from(error: ShareError) -> Self {
        match error {
            ShareError::System(message) => MediaError::Codec(message),
            other => MediaError::Unavailable(other.to_string()),
        }
    }
}

/// Rappel du sélecteur, appelé une fois, depuis un fil du système.
pub type PickDone = Box<dyn FnOnce(Result<PickedShare, ShareError>) + Send>;

/// Partager est-il possible sur ce système ? (F129)
pub fn support() -> ShareSupport {
    imp::support()
}

/// Version du système, celle que lit la règle du partage, pour « À propos »
/// (F147) : « 15.2.1 » sous macOS, « 11 (26100) » sous Windows ; `None`
/// ailleurs ou si le système ne la donne pas.
pub fn system_version() -> Option<String> {
    imp::system_version()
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

/// Tampon d'image de `core-video`, celui que dessine `gpui::surface`.
#[cfg(target_os = "macos")]
pub use core_video::pixel_buffer::CVPixelBuffer;

/// Copie une image décodée dans un tampon que `gpui::surface` dessine sans
/// conversion (macOS) : NV12 pleine plage, adossé à une IOSurface.
#[cfg(target_os = "macos")]
pub fn video_surface(
    frame: &disvoice_client_core::media::VideoFrame,
) -> Result<CVPixelBuffer, MediaError> {
    macos::pixel_buffer(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_unavailable_reason_reads_as_a_sentence() {
        let too_old = UnavailableReason::SystemTooOld {
            minimum: "macOS 14",
        };
        assert_eq!(too_old.to_string(), "il faut macOS 14 ou plus");
        assert_eq!(
            UnavailableReason::NotSupported.to_string(),
            "non pris en charge sur ce système"
        );
        let missing = UnavailableReason::MissingComponent {
            component: "Media Foundation",
        };
        assert_eq!(
            missing.to_string(),
            "composant du système manquant : Media Foundation"
        );
        assert_eq!(
            ShareError::Unavailable(missing).to_string(),
            "partage indisponible : composant du système manquant : Media Foundation"
        );
    }
}
