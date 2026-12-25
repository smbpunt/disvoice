//! Launcher (F448 to F455): what one is about to share, seen by oneself alone.
//! Its three tabs, the screen or the window chosen in the first two (the
//! camera of the third is in `webcam`), and the settings before "Share". It
//! opens captures and closes them; only "Share" hands one over to the channel
//! (F486). The whole state goes with its closing: nothing of what was listed
//! or chosen is kept (F451). The user's actions are in `launcher_actions`, the
//! answers of the engine and what closes a tab in `launcher_events`.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{ShareAudio, ShareSource};

use super::super::intent::LauncherTab;
use super::share::{Place, SentSound, SharedSource};
use crate::i18n::Translated;
use crate::media::{
    CameraAccess, CameraError, CameraOption, ShareQuality, SourceKey, SourceOption, SourcePicture,
    SourceTitle,
};

/// Open launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Launcher {
    /// Voice where it shares: it closes when that one is left or lost.
    pub(crate) place: Place,
    pub(crate) tab: LauncherTab,
    pub(crate) step: Step,
    pub(crate) listing: Listing,
    /// Last picture of each source of the list (F452).
    pub(super) pictures: HashMap<SourceKey, Arc<SourcePicture>>,
    /// Screen or window in the preview.
    pub(crate) chosen: Option<Chosen>,
    /// What is to replace it, not open yet.
    pub(crate) opening: Option<Opening>,
    pub(crate) cameras: CameraShelf,
    /// What the last action or the last event has to say.
    pub(crate) problem: Option<Problem>,
}

/// Step of the launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Choice of the source (F450).
    Source,
    /// Settings of the one chosen (F454).
    Settings,
}

/// Screens and windows offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Listing {
    /// Asked of the system.
    Loading,
    /// Listed by the client (Windows).
    Listed(Vec<SourceOption>),
    /// The system has its own picker (macOS).
    System,
}

/// Screen or window seen in the preview, captured for it alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chosen {
    /// Its place in the list; `None`: chosen in the picker of the system.
    pub(crate) key: Option<SourceKey>,
    pub(crate) title: Option<SourceTitle>,
    pub(crate) source: ShareSource,
    /// Whether the system captures its sound.
    pub(crate) audio: ShareAudio,
    /// Quality it is captured at.
    pub(crate) quality: ShareQuality,
    pub(crate) presence: Presence,
    pub(crate) capture: Capture,
}

/// Which capture the preview shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Capture {
    /// One opened by the launcher.
    Own,
    /// The one that is shared, as it is (F458): nothing more is opened.
    Shared,
    /// A second one of the source that is shared, with another setting, to
    /// replace the first: nothing without that share.
    SharedAgain,
}

/// Is the chosen source still there (F452)?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    Here,
    /// Window closed, screen unplugged.
    Gone,
}

/// Capture asked of the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Opening {
    pub(crate) what: Opened,
    pub(crate) quality: ShareQuality,
}

/// What it captures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Opened {
    /// This source of the list.
    Listed(SourceKey),
    /// Whatever is chosen in the picker of the system, open meanwhile.
    System,
    /// The source already in the preview, with another setting.
    Same,
}

/// Cameras offered, by their name alone (F453).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CameraShelf {
    /// `None` while they are being read.
    pub(crate) list: Option<Vec<CameraOption>>,
    /// Does the system let Disvoice film (F449)?
    pub(crate) access: CameraAccess,
}

/// Message of the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Problem {
    /// A screen or a window that does not open.
    Source(Translated),
    /// A camera that does not open, or went away.
    Camera(CameraTrouble),
}

/// Why a camera does not open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CameraTrouble {
    /// A reason with its own message (F449).
    Refused(CameraError),
    /// It was open, and went away.
    Lost,
    /// Another one, as the system tells it.
    Other(Translated),
}

impl Chosen {
    /// The source that is shared, as it is.
    pub(super) fn shared(shared: &SharedSource) -> Self {
        Self {
            key: shared.key,
            title: shared.title.clone(),
            source: shared.source,
            audio: match shared.sound {
                SentSound::Sent | SentSound::LeftOut => ShareAudio::WithAudio,
                SentSound::NotCaptured => ShareAudio::Silent,
            },
            quality: shared.quality,
            presence: Presence::Here,
            capture: Capture::Shared,
        }
    }
}

impl Launcher {
    pub(super) fn new(place: Place, tab: LauncherTab) -> Self {
        Self {
            place,
            tab,
            step: Step::Source,
            listing: Listing::Loading,
            pictures: HashMap::new(),
            chosen: None,
            opening: None,
            cameras: CameraShelf {
                list: None,
                access: CameraAccess::Granted,
            },
            problem: None,
        }
    }

    /// Screen or window that "Share" would send, if any.
    pub(crate) fn ready(&self) -> Option<&Chosen> {
        let chosen = self.chosen.as_ref()?;
        (self.opening.is_none() && chosen.presence == Presence::Here).then_some(chosen)
    }

    /// Picture of a listed source, once drawn.
    pub(crate) fn picture(&self, key: SourceKey) -> Option<&Arc<SourcePicture>> {
        self.pictures.get(&key)
    }

    pub(super) fn listed(&self, key: SourceKey) -> Option<&SourceOption> {
        let Listing::Listed(sources) = &self.listing else {
            return None;
        };
        sources.iter().find(|source| source.key == key)
    }
}
