//! Partage d'écran sous Windows (F117, F121, F122) :
//!
//! - **Sélecteur** : liste des écrans et des fenêtres construite ici
//!   ([`sources`]) et dessinée par le client ; [`open`] ouvre la source
//!   choisie. Le sélecteur du système (`pick`) n'est pas utilisé : il ne dit
//!   pas quelle fenêtre a été choisie, donc pas de quel processus capturer
//!   le son.
//! - **Image** : Windows.Graphics.Capture (curseur compris), conversion en
//!   NV12 à la taille voulue par le processeur vidéo de Direct3D 11, puis
//!   relecture en mémoire : les traits de `client-core` font passer des
//!   images en mémoire (coût de la relecture non mesuré).
//! - **Son** : bouclage WASAPI par processus, « ce processus et ses
//!   enfants » pour une fenêtre, « tout sauf Disvoice » pour un écran.
//!   Absent avant la build 20348 (Windows 10) : le partage part sans son.
//! - **Codec** : encodeur H.264 de Media Foundation (matériel s'il y en a
//!   un qui accepte des images en mémoire, logiciel sinon) et décodeur
//!   H.264 de Media Foundation, chacun dans son propre fil COM.
//!
//! Les règles (version, liste, taille, format du son, rythme, flux H.264)
//! sont des fonctions pures, compilées et testées sur tous les systèmes ;
//! le reste n'existe que sous Windows.

// Hors Windows, seules les règles pures sont compilées (pour leurs tests) :
// les fonctions qui les appellent n'existent pas.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

mod audio_format;
#[cfg(test)]
mod codec_skip;
mod exchange;
mod h264;
mod keyframes;
mod nv12;
mod pacing;
mod picker;
mod rates;
mod sizing;
mod stable_size;
mod ticks;
mod version;

#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod com;
#[cfg(windows)]
mod decoder;
#[cfg(windows)]
mod encoder;
#[cfg(windows)]
mod gpu;
#[cfg(windows)]
mod mf;
#[cfg(windows)]
mod mfplat;
#[cfg(windows)]
mod share_audio;
#[cfg(all(test, windows))]
mod tests;

pub use picker::{SourceChoice, SourceEntry};

#[cfg(windows)]
pub use platform::{open, sources};
#[cfg(windows)]
pub(crate) use platform::{pick, support, system_version, video_decoder, video_encoder};

#[cfg(windows)]
mod platform {
    use disvoice_client_core::media::{VideoDecoder, VideoEncoder};
    use disvoice_protocol::ShareSource;

    use super::capture::WindowsScreen;
    use super::encoder::{EncoderChoice, MfEncoder};
    use super::picker::{self, SourceChoice, SourceEntry, Target};
    use super::share_audio::{Loopback, ProcessLoopback};
    use super::{capture, decoder, mfplat, version};
    use crate::share::{PickDone, PickedShare, ShareError, ShareSupport, UnavailableReason};

    /// Version de Windows, pour « À propos » (F147).
    pub(crate) fn system_version() -> Option<String> {
        version::current_build().map(version::label)
    }

    /// Partager est-il possible ? Windows 10 1903 au moins, et
    /// Windows.Graphics.Capture présent (absent de certaines éditions
    /// serveur).
    pub(crate) fn support() -> ShareSupport {
        if !version::capture_allowed(version::current_build()) {
            return ShareSupport::Unavailable(UnavailableReason::SystemTooOld {
                minimum: version::CAPTURE_MIN_LABEL,
            });
        }
        if !capture::is_supported() {
            return ShareSupport::Unavailable(UnavailableReason::NotSupported);
        }
        if !mfplat::is_present() {
            tracing::warn!("partage indisponible : {}", mfplat::COMPONENT);
            return ShareSupport::Unavailable(UnavailableReason::MissingComponent {
                component: mfplat::COMPONENT,
            });
        }
        ShareSupport::Available
    }

    /// Le sélecteur du système n'est pas utilisé sous Windows (voir le
    /// module) : le client montre [`sources`] et appelle [`open`].
    pub(crate) fn pick(done: PickDone) {
        done(Err(ShareError::Unavailable(
            UnavailableReason::NotSupported,
        )));
    }

    /// Écrans et fenêtres partageables, pour le sélecteur du client : les
    /// écrans d'abord (le principal en premier), puis les fenêtres de
    /// premier plan, sans celles de Disvoice. Vide si le système ne rend
    /// rien (session sans bureau) ; ne panique pas.
    pub fn sources() -> Vec<SourceEntry> {
        picker::build_list(picker::monitors(), picker::windows(), std::process::id())
    }

    /// Ouvre la source choisie dans [`sources`] : la capture de l'image, et
    /// celle du son si ce Windows sait isoler le son d'une application
    /// (F122) ; sinon `audio` est `None` et le partage part sans son. La
    /// capture ne démarre qu'au `start` des sources rendues.
    pub fn open(choice: &SourceChoice) -> Result<PickedShare, ShareError> {
        if let ShareSupport::Unavailable(reason) = support() {
            return Err(ShareError::Unavailable(reason));
        }
        let (target, kind, loopback) = match &choice.0 {
            Target::Monitor { device, .. } => {
                let handle = picker::find_monitor(&picker::monitors(), device)
                    .ok_or_else(|| ShareError::System("l'écran choisi n'existe plus".into()))?;
                let target = Target::Monitor {
                    handle,
                    device: device.clone(),
                };
                let loopback = Loopback::ExcludeTree(std::process::id());
                (target, ShareSource::Screen, loopback)
            }
            Target::Window { hwnd, pid } => {
                if !picker::window_exists(*hwnd, *pid) {
                    return Err(ShareError::System("la fenêtre choisie est fermée".into()));
                }
                (
                    choice.0.clone(),
                    ShareSource::Window,
                    Loopback::IncludeTree(*pid),
                )
            }
        };
        let audio = version::app_audio_allowed(version::current_build())
            .then(|| Box::new(ProcessLoopback::new(loopback)) as _);
        if audio.is_none() {
            tracing::info!("bouclage audio par processus absent : partage sans son");
        }
        Ok(PickedShare {
            video: Box::new(WindowsScreen::new(target, kind)),
            audio,
        })
    }

    /// Encodeur H.264 de Media Foundation, matériel d'abord.
    pub(crate) fn video_encoder() -> Result<Box<dyn VideoEncoder>, ShareError> {
        MfEncoder::new(EncoderChoice::HardwareFirst)
            .map(|encoder| Box::new(encoder) as _)
            .map_err(|error| ShareError::System(error.to_string()))
    }

    /// Décodeur H.264 de Media Foundation.
    pub(crate) fn video_decoder() -> Result<Box<dyn VideoDecoder>, ShareError> {
        decoder::MfDecoder::new()
            .map(|decoder| Box::new(decoder) as _)
            .map_err(|error| ShareError::System(error.to_string()))
    }
}
