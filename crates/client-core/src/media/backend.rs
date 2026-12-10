//! What the system provides to the share interface (F117, F129):
//! share availability, source choice and codecs. Two
//! small traits defined here, on the consumer side: [`SourcePicker`] and
//! [`VideoCodecs`], implemented by `crates/platform` (macOS, Windows,
//! "unavailable" elsewhere) and by the test fakes. The client passes them
//! at application launch (`app::ShareBackend`).

use disvoice_protocol::ShareSource;

use super::MediaError;
use super::traits::{ScreenSource, ShareAudioSource, VideoDecoder, VideoEncoder};

/// Is screen sharing possible on this system? (F129)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareSupport {
    /// Sharing is possible: the "Share" button is offered.
    Available,
    /// Sharing is impossible: the button is shown as unavailable.
    /// Watching remains possible if a decoder exists.
    Unavailable(UnavailableReason),
}

/// Why sharing is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnavailableReason {
    /// The system is too old; `minimum` is the first version that
    /// is suitable, as it is displayed (for example "macOS 14").
    SystemTooOld {
        /// Version minimale, en clair.
        minimum: &'static str,
    },
    /// This system has no implementation (Linux in V1.2).
    NotSupported,
    /// A system component is missing; `component` says which, as it is
    /// displayed (Media Foundation, absent from N editions of Windows without
    /// the Media Feature Pack).
    MissingComponent {
        /// Composant manquant, en clair.
        component: &'static str,
    },
}

impl std::fmt::Display for UnavailableReason {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SystemTooOld { minimum } => write!(formatter, "il faut {minimum} ou plus"),
            Self::NotSupported => formatter.write_str("non pris en charge sur ce système"),
            Self::MissingComponent { component } => {
                write!(formatter, "composant du système manquant : {component}")
            }
        }
    }
}

/// Chosen source: the image, and the sound if it can be captured (F122).
pub struct PickedShare {
    /// Screen or window chosen.
    pub video: Box<dyn ScreenSource>,
    /// Sound of the screen (without Disvoice) or of the window's application;
    /// `None`: the share goes out without sound.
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

/// Failure of a source choice.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PickError {
    /// The user closed the picker without choosing anything.
    #[error("aucune source choisie")]
    Cancelled,
    /// Sharing is impossible on this system.
    #[error("partage indisponible : {0}")]
    Unavailable(UnavailableReason),
    /// The system refused or failed (permission, source gone...).
    #[error("{0}")]
    Failed(String),
}

/// Identifier of a listed source, specific to a list: choosing a source
/// of a list replaced since fails instead of opening another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceKey(pub u64);

/// Source offered by the picker drawn by the client (Windows):
/// the implementation keeps what is needed to open it, the list carries only what is needed to
/// display and designate it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceOption {
    /// What designates it to [`SourcePicker::pick`].
    pub key: SourceKey,
    /// Whole screen or window.
    pub kind: ShareSource,
    /// Name of the screen or title of the window.
    pub title: SourceTitle,
    /// Executable of the window, if known.
    pub process: Option<String>,
    /// Minimised window: its capture shows nothing until it is
    /// restored.
    pub minimized: bool,
}

/// Name of a picker source. A screen is described by data, and
/// its label is formed in the displayed language (F187); a window keeps
/// the title the system gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceTitle {
    /// Whole screen.
    Screen(ScreenName),
    /// Window, with its title.
    Window(String),
}

/// What names a screen in the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenName {
    /// Rank in the list: 1 for the main one, then left to right.
    pub rank: usize,
    /// Main screen of the system.
    pub primary: bool,
    /// Largeur, en pixels.
    pub width: u32,
    /// Hauteur, en pixels.
    pub height: u32,
}

/// Callback of a source choice, called once, from any thread.
pub type PickDone = Box<dyn FnOnce(Result<PickedShare, PickError>) + Send>;

/// Share availability and source choice (F117, F129).
pub trait SourcePicker: Send + Sync {
    /// Is sharing possible here?
    fn support(&self) -> ShareSupport;

    /// Sources to show in the client's picker, or `None` if the
    /// system has its own picker (macOS). May block: called outside
    /// Tokio tasks.
    fn sources(&self) -> Option<Vec<SourceOption>>;

    /// Opens the source `choice` (a key of the last list returned by
    /// [`Self::sources`], otherwise failure) or, with `None`, the system's
    /// picker; `done` receives the result, once. May block:
    /// called outside Tokio tasks.
    fn pick(&self, choice: Option<SourceKey>, done: PickDone);
}

/// System H.264 codecs (F117, F120). May block on creation:
/// called outside Tokio tasks.
pub trait VideoCodecs: Send + Sync {
    /// Encoder of an outgoing share.
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError>;

    /// Decoder of a watched share.
    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError>;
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
            PickError::Unavailable(missing).to_string(),
            "partage indisponible : composant du système manquant : Media Foundation"
        );
    }
}
