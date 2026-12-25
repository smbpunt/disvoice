//! What the system provides to the share interface (F117, F129):
//! share availability, source choice and codecs. Two
//! small traits defined here, on the consumer side: [`SourcePicker`] and
//! [`VideoCodecs`], implemented by `crates/platform` (macOS, Windows,
//! "unavailable" elsewhere) and by the test fakes. The client passes them
//! at application launch (`app::ShareBackend`).

use std::sync::Arc;

use disvoice_protocol::ShareSource;

use super::MediaError;
use super::display::DisplayBuffer;
use super::frame::FrameSize;
use super::source_picture::SourcePicture;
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
    /// The source is gone: window closed, screen unplugged, or a key that
    /// designates nothing here.
    #[error("the chosen source is gone")]
    Gone,
    /// The window has been minimised since it was listed: its capture would
    /// show nothing.
    #[error("the chosen window is minimised")]
    Minimized,
    /// The system refused or failed (permission...).
    #[error("{0}")]
    Failed(String),
}

/// Identity of a listed source: the same from one list to the next as long
/// as the source exists, so that a refresh keeps the choice (F452). Opening
/// one that is gone fails, it never opens another one.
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
}

/// What [`SourcePicker::pick`] opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickRequest {
    /// This source of the list drawn by the client (Windows).
    Listed(SourceKey),
    /// The system's picker (macOS), on the screens or on the windows;
    /// `None`: on both.
    System(Option<ShareSource>),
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

/// Share availability and source choice (F117, F129, F448, F451, F452).
///
/// - Windows: [`Self::sources`] gives the list, without the windows of
///   Disvoice nor the minimised ones; [`Self::picture`] what to draw for
///   each; [`Self::pick`] opens one by its key. The client refreshes both
///   while it shows them (every 3 seconds). A source missing from a new
///   list can no longer be chosen: it is gone, or its window is minimised.
///   One already started is only lost once its sink says so.
/// - macOS: [`Self::sources`] is `None`, [`Self::pick`] shows the picker of
///   the system. It can be shown again at any time, a share running or not.
///
/// Nothing is remembered here from one call to the next: what was listed,
/// drawn or chosen is only known to the caller (F451).
///
/// Opening a source closes no other: each [`PickedShare`] is independent,
/// and captures nothing before its sources are started (F456). An answer
/// that comes too late is therefore just dropped, nothing has been
/// captured (F448). A source that goes away once started says so through
/// [`FrameSink::end`](super::FrameSink::end).
pub trait SourcePicker: Send + Sync {
    /// Is sharing possible here?
    fn support(&self) -> ShareSupport;

    /// Sources to show in the client's picker, or `None` if the
    /// system has its own picker (macOS). May block: called outside
    /// Tokio tasks.
    fn sources(&self) -> Option<Vec<SourceOption>>;

    /// What to draw for a source of [`Self::sources`], as it is now. Meant
    /// to be called for one source after the other: a window that does not
    /// answer blocks for a second at most, and costs nothing to the next
    /// calls until it wakes up. Never starts a capture. Always
    /// [`SourcePicture::Missing`] where the system has its own picker.
    /// Called outside Tokio tasks.
    fn picture(&self, source: SourceKey) -> SourcePicture;

    /// Opens a source; `done` receives the result, once. A key on macOS is
    /// [`PickError::Gone`], the system's picker on Windows
    /// [`PickError::Unavailable`]. The system's picker shown while another request
    /// waits for its answer cancels that one ([`PickError::Cancelled`]).
    /// May block: called outside Tokio tasks.
    fn pick(&self, request: PickRequest, done: PickDone);
}

/// System H.264 codecs (F117, F120). May block on creation:
/// called outside Tokio tasks.
pub trait VideoCodecs: Send + Sync {
    /// Encoder of an outgoing share.
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError>;

    /// Decoder of a watched video.
    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError>;

    /// New buffer where the pictures of this size are prepared for the
    /// screen; `None` (by default) where they are drawn from memory.
    fn display_buffer(
        &self,
        size: FrameSize,
    ) -> Result<Option<Arc<dyn DisplayBuffer>>, MediaError> {
        let _ = size;
        Ok(None)
    }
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
