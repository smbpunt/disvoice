//! Launcher (F448 to F455, F458): tabs, preview, settings, menu of its button.

use disvoice_protocol::{VideoDefinition, WebcamDefinition};

use super::{Lang, en, fr};
use crate::media::{Definition, Smoothness};

/// Label of the launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherLabel {
    /// Title of the launcher.
    Title,
    /// Button of the call bar, nothing being shared.
    OpenButton,
    /// What it does.
    OpenHint,
    /// The same button while something is shared (F458).
    MenuButton,
    /// What it does then.
    MenuHint,
    /// Row of that menu.
    StopScreen,
    /// Row of that menu.
    StopWindow,
    /// Row of that menu.
    StopWebcam,
    /// Row of that menu: another source, or other settings.
    Change,
    /// Row of that menu.
    AddWebcam,
    /// Row of that menu.
    AddShare,
    /// Webcam announced, not accepted yet.
    WebcamStarting,
    /// Permanent indication of one's own webcam.
    WebcamOn,
    /// Tab.
    Screens,
    /// Tab.
    Windows,
    /// Tab.
    Cameras,
    /// Preview, nothing being chosen.
    NothingChosen,
    /// Preview of a screen or a window being opened.
    OpeningSource,
    /// Preview of a camera being opened.
    OpeningCamera,
    /// Preview while the picker of the system is open.
    ChoosingScreen,
    /// Same, for a window.
    ChoosingWindow,
    /// Preview of a source that went away (F452).
    SourceGone,
    /// List not read yet.
    SearchingSources,
    /// Empty list.
    NoScreen,
    /// Empty list.
    NoWindow,
    /// Empty list.
    NoCamera,
    /// Opens the picker of the system (F448).
    ChooseScreen,
    /// Same, for a window.
    ChooseWindow,
    /// Source chosen in the picker of the system, a screen.
    SystemSource,
    /// Same, a window.
    SystemWindow,
    /// The system refuses the cameras (F449).
    AccessDenied,
    /// The system has never asked (F449).
    AccessNotAsked,
    /// Opens the settings of the system (F449).
    OpenSettings,
    /// Impossible tab: no cameras on this system.
    NoCamerasHere,
    /// Impossible tab: the right of the channel (F469).
    ShareNotAllowed,
    /// Same, for the webcam.
    WebcamNotAllowed,
    /// Impossible tab: a share is being announced.
    Starting,
    /// To the settings.
    Next,
    /// To the choice.
    Back,
    /// The only button that sends anything (F455).
    Share,
    /// Setting.
    DefinitionTitle,
    /// Setting.
    PaceTitle,
    /// Setting.
    Sound,
    /// Why that setting cannot change (F122).
    NoSound,
    /// Definition of a share (F121).
    Definition(Definition),
    /// Its images per second.
    Smoothness(Smoothness),
    /// Definition of the webcam (F471).
    WebcamDefinition(WebcamDefinition),
}

impl LauncherLabel {
    /// Text in the language asked for.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::launcher::label(self),
            Lang::En => en::launcher::label(self),
        }
    }
}

/// The same in every language.
pub(super) fn webcam_definition(definition: WebcamDefinition) -> &'static str {
    match definition.get() {
        VideoDefinition::P480 => "480p",
        VideoDefinition::P720 => "720p",
        VideoDefinition::P1080 => "1080p",
        VideoDefinition::P1440 => "1440p",
    }
}
