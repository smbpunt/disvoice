//! Tabbed settings page (F61): audio and microphone (F62, F146),
//! shortcuts (F142), notifications (F349), appearance (F161, F186), profile and identity (F63, F304), about (F147, F148) with the
//! hidden logs (F64, F149). Each tab lets through only its
//! actions.

use std::path::PathBuf;

use super::super::field_text::Revisions;
use super::super::intent::{
    FilesIntent, Intent, LinkPreviewIntent, LogLevelFilter, ModifierKey, NotifyIntent, SettingsTab,
    ShortcutAction, ShortcutLine, Slider,
};
use super::super::log_view::LogBuffer;
use super::identity::IdentityPanel;
use super::profile::{ProfilePage, profile_accepts};
use crate::audio::DeviceInfo;
use crate::i18n::Translated;
use crate::input::HeldKey;

/// List of devices offered (F22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DeviceList {
    /// Enumeration in progress.
    Loading,
    /// Input and output devices available.
    Ready {
        inputs: Vec<DeviceInfo>,
        outputs: Vec<DeviceInfo>,
    },
    /// Enumeration impossible.
    Failed(Translated),
}

/// "Logs" tab: last lines read and filter (F64).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LogPanel {
    pub(crate) buffer: LogBuffer,
    pub(crate) filter: LogLevelFilter,
    /// Last reading of the file impossible.
    pub(crate) error: Option<String>,
}

impl LogPanel {
    /// Result of reading the end of the file.
    pub(crate) fn read(&mut self, lines: Result<Vec<String>, String>) {
        match lines {
            Ok(lines) => {
                self.error = None;
                for line in lines {
                    self.buffer.push(line);
                }
            }
            Err(error) => self.error = Some(error),
        }
    }
}

/// Input of a key held to speak (F100, F432) or of a shortcut (F143).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum KeyCapture {
    /// No input.
    #[default]
    Idle,
    /// Push-to-talk or priority speaker: waiting for a key or a mouse button,
    /// with the modifiers held so far.
    Held(HeldKey, Chord),
    /// Microphone or headset shortcut: waiting for a key or a
    /// mouse button, with the modifiers held at the press.
    Shortcut(ShortcutAction),
}

impl KeyCapture {
    /// Row being entered.
    pub(crate) fn line(self) -> Option<ShortcutLine> {
        match self {
            Self::Idle => None,
            Self::Held(key, _) => Some(key.line()),
            Self::Shortcut(action) => Some(ShortcutLine::Toggle(action)),
        }
    }
}

/// Modifiers held during input. A modifier alone is kept
/// only on its release, if nothing else was pressed in the meantime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Chord {
    /// Aucun modificateur tenu.
    Free,
    /// Un seul modificateur, encore tenu.
    Single(ModifierKey),
    /// Another key or modifier was added.
    Combination,
}

/// Outcome of a change of the held modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChordStep {
    /// La saisie continue.
    Pending(Chord),
    /// Modifier released alone: it is the chosen key.
    Chosen(ModifierKey),
    /// Combination released: refused.
    Refused,
}

impl Chord {
    /// Modificateurs maintenant tenus : `held`.
    pub(crate) fn next(self, held: &[ModifierKey]) -> ChordStep {
        match (self, held) {
            (Self::Free, []) => ChordStep::Pending(Self::Free),
            (Self::Single(key), []) => ChordStep::Chosen(key),
            (Self::Combination, []) => ChordStep::Refused,
            (Self::Free, [key]) => ChordStep::Pending(Self::Single(*key)),
            (Self::Single(kept), [key]) if kept == *key => ChordStep::Pending(self),
            (Self::Single(_) | Self::Combination, [_]) | (_, [_, _, ..]) => {
                ChordStep::Pending(Self::Combination)
            }
        }
    }
}

/// "Shortcuts" tab: input of the push-to-talk key and of the
/// shortcuts (F142).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ShortcutsPanel {
    pub(crate) capture: KeyCapture,
    /// Last key refused during input (combination, invalid
    /// name, already taken by another row).
    pub(crate) capture_error: Option<Translated>,
}

/// Log export (F148).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum ExportState {
    /// Nothing exported since the settings were opened.
    #[default]
    Idle,
    /// Archive being written.
    Running,
    /// Archive written at this path.
    Written(PathBuf),
    /// Failure, explained.
    Failed(Translated),
}

/// Tab displayed and its state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    Audio,
    Shortcuts(ShortcutsPanel),
    Notifications,
    Appearance,
    Profile(Box<ProfilePage>),
    About,
}

/// Settings page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SettingsPanel {
    /// Devices, enumerated when the page opens.
    pub(crate) devices: DeviceList,
    pub(crate) page: SettingsPage,
    /// Log export (F148), kept from one tab to the other: its outcome
    /// is displayed on returning to "About".
    pub(crate) export: ExportState,
    /// Logs opened by the triple click on the version (F149): `None`
    /// until then, then displayed under "About" until leaving the
    /// settings.
    logs: Option<LogPanel>,
}

impl SettingsPanel {
    /// Page open on the audio tab.
    pub(crate) fn new() -> Self {
        Self {
            devices: DeviceList::Loading,
            page: SettingsPage::Audio,
            export: ExportState::Idle,
            logs: None,
        }
    }

    /// Tab displayed.
    pub(crate) fn tab(&self) -> SettingsTab {
        match self.page {
            SettingsPage::Audio => SettingsTab::Audio,
            SettingsPage::Shortcuts(_) => SettingsTab::Shortcuts,
            SettingsPage::Notifications => SettingsTab::Notifications,
            SettingsPage::Appearance => SettingsTab::Appearance,
            SettingsPage::Profile(_) => SettingsTab::Profile,
            SettingsPage::About => SettingsTab::About,
        }
    }

    /// Changes tab; the tab left starts from zero on return (the open
    /// logs stay open, read again from the end of the file).
    pub(crate) fn show(&mut self, tab: SettingsTab, revisions: &mut Revisions) {
        if tab == self.tab() {
            return;
        }
        self.page = match tab {
            SettingsTab::Audio => SettingsPage::Audio,
            SettingsTab::Shortcuts => SettingsPage::Shortcuts(ShortcutsPanel::default()),
            SettingsTab::Notifications => SettingsPage::Notifications,
            SettingsTab::Appearance => SettingsPage::Appearance,
            SettingsTab::Profile => SettingsPage::Profile(Box::new(ProfilePage::new(revisions))),
            SettingsTab::About => {
                // File following resumes from the end: the view starts
                // from zero, like the old "Logs" tab.
                if let Some(logs) = &mut self.logs {
                    *logs = LogPanel::default();
                }
                SettingsPage::About
            }
        };
    }

    /// Opens the logs under "About" (F149); already open, nothing
    /// changes.
    pub(crate) fn reveal_logs(&mut self) {
        if self.logs.is_none() {
            self.logs = Some(LogPanel::default());
        }
    }

    /// Row being input in the "Shortcuts" tab, if there is
    /// one.
    pub(crate) fn capture_line(&self) -> Option<ShortcutLine> {
        self.shortcuts().and_then(|panel| panel.capture.line())
    }

    fn shortcuts(&self) -> Option<&ShortcutsPanel> {
        match &self.page {
            SettingsPage::Shortcuts(panel) => Some(panel),
            SettingsPage::Audio
            | SettingsPage::Notifications
            | SettingsPage::Appearance
            | SettingsPage::Profile(_)
            | SettingsPage::About => None,
        }
    }

    /// "Shortcuts" tab, if it is displayed.
    pub(crate) fn shortcuts_mut(&mut self) -> Option<&mut ShortcutsPanel> {
        match &mut self.page {
            SettingsPage::Shortcuts(panel) => Some(panel),
            SettingsPage::Audio
            | SettingsPage::Notifications
            | SettingsPage::Appearance
            | SettingsPage::Profile(_)
            | SettingsPage::About => None,
        }
    }

    /// Identity part of the "Profile" tab, if it is displayed.
    pub(crate) fn identity_mut(&mut self) -> Option<&mut IdentityPanel> {
        self.profile_mut().map(|page| &mut page.identity)
    }

    /// "Profile" tab, if it is displayed.
    pub(crate) fn profile_mut(&mut self) -> Option<&mut ProfilePage> {
        match &mut self.page {
            SettingsPage::Profile(page) => Some(page),
            SettingsPage::Audio
            | SettingsPage::Shortcuts(_)
            | SettingsPage::Notifications
            | SettingsPage::Appearance
            | SettingsPage::About => None,
        }
    }

    /// Logs displayed under "About", if they are.
    pub(crate) fn logs(&self) -> Option<&LogPanel> {
        match self.page {
            SettingsPage::About => self.logs.as_ref(),
            SettingsPage::Audio
            | SettingsPage::Shortcuts(_)
            | SettingsPage::Notifications
            | SettingsPage::Appearance
            | SettingsPage::Profile(_) => None,
        }
    }

    /// Is the logs view displayed?
    pub(crate) fn logs_shown(&self) -> bool {
        self.logs().is_some()
    }

    /// Logs displayed under "About", if they are.
    pub(crate) fn logs_mut(&mut self) -> Option<&mut LogPanel> {
        match self.page {
            SettingsPage::About => self.logs.as_mut(),
            SettingsPage::Audio
            | SettingsPage::Shortcuts(_)
            | SettingsPage::Notifications
            | SettingsPage::Appearance
            | SettingsPage::Profile(_) => None,
        }
    }

    /// Escape: first gives up what the tab has in progress; `false` if
    /// there was nothing (the page then closes).
    pub(crate) fn cancel(&mut self) -> bool {
        match &mut self.page {
            SettingsPage::Profile(page) => page.cancel(),
            SettingsPage::Shortcuts(shortcuts) => {
                let waiting = shortcuts.capture != KeyCapture::Idle;
                shortcuts.capture = KeyCapture::Idle;
                waiting
            }
            SettingsPage::Audio
            | SettingsPage::Notifications
            | SettingsPage::Appearance
            | SettingsPage::About => false,
        }
    }

    /// Is the action possible on the displayed tab? Changing
    /// tab always is.
    pub(crate) fn accepts(&self, intent: &Intent) -> bool {
        if matches!(intent, Intent::ShowSettingsTab(_)) {
            return true;
        }
        match self.page {
            SettingsPage::Audio => audio_accepts(intent),
            SettingsPage::Shortcuts(_) => matches!(
                intent,
                Intent::StartKeyCapture
                    | Intent::CaptureKey(_)
                    | Intent::CaptureMouse(..)
                    | Intent::ModifiersChanged(_)
                    | Intent::EditShortcut(_)
                    | Intent::ClearShortcut(_)
            ),
            SettingsPage::Notifications => matches!(
                intent,
                Intent::Notify(
                    NotifyIntent::ToggleSystem
                        | NotifyIntent::ToggleEveryone
                        | NotifyIntent::ToggleReplies
                        | NotifyIntent::TogglePreview
                        | NotifyIntent::ToggleQuietSounds
                        | NotifyIntent::DefaultLevel(_)
                        | NotifyIntent::OpenSystemSettings
                )
            ),
            SettingsPage::Appearance => {
                matches!(
                    intent,
                    Intent::SetTheme(_)
                        | Intent::Theme(_)
                        | Intent::ToggleFixedBackdrop
                        | Intent::ToggleServerThemes
                        | Intent::SetLanguage(_)
                        | Intent::Files(
                            FilesIntent::SetDownloadFolder(_)
                                | FilesIntent::ToggleGifAutoplay
                                | FilesIntent::ToggleProfilePhotos
                        )
                        | Intent::LinkPreview(LinkPreviewIntent::ToggleHidden)
                        | Intent::Desktop(_)
                )
            }
            SettingsPage::Profile(_) => profile_accepts(intent),
            SettingsPage::About => matches!(
                intent,
                Intent::ClickVersion(_) | Intent::ExportLogs(_) | Intent::FilterLogs(_)
            ),
        }
    }
}

/// Actions of the "Audio and microphone" tab, advanced settings included
/// (F146).
fn audio_accepts(intent: &Intent) -> bool {
    matches!(
        intent,
        Intent::Slide(Slider::Threshold | Slider::Gain | Slider::CueVolume, _)
            | Intent::SelectInput(_)
            | Intent::SelectOutput(_)
            | Intent::SetNoiseReduction(_)
            | Intent::ToggleEchoCancellation
            | Intent::Cues(_)
            | Intent::Unheard(_)
            | Intent::SetActivation(_)
            | Intent::ToggleAdvancedAudio
            | Intent::StartMicTest
            | Intent::StopMicTest
    )
}

#[cfg(test)]
mod tests;
