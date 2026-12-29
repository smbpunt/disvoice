//! Panels displayed, already computed: settings page (audio, shortcuts,
//! identity, about), admin token, user card. The administration menu is in
//! [`super::admin_types`].

use super::super::intent::{Intent, SettingsTab, Slider};
use super::{AboutView, AppView, AppearanceView, FieldView, ModalView, ShortcutsView};
use crate::app::audio_prefs::Disclosure;
use crate::audio::{Activation, DeviceChoice, NoiseReduction};

/// Slider: continuous bar with its handle (R6), displayed value and
/// position on the track. A click or drag on the bar sends
/// `Intent::Slide`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SliderView {
    /// Setting.
    pub slider: Slider,
    /// Label.
    pub label: String,
    /// Valeur lisible.
    pub value: String,
    /// Handle position on the track, from 0 to 1000 (also the marker of the
    /// threshold on the microphone level).
    pub permille: u16,
}

/// Device offered (F22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceOption {
    /// Choice to send.
    pub choice: DeviceChoice,
    /// Nom lisible.
    pub name: String,
    /// Choix actuel.
    pub selected: bool,
}

/// Available devices (F22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DevicesView {
    /// Enumeration in progress.
    Loading,
    /// Inputs and outputs, "system default" first.
    Ready {
        /// Micros.
        inputs: Vec<DeviceOption>,
        /// Sorties.
        outputs: Vec<DeviceOption>,
    },
    /// Enumeration impossible.
    Failed(String),
}

/// Live microphone level (F20), on the same scale as the threshold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelView {
    /// Position on the track, from 0 to 1000.
    pub permille: u16,
    /// Above the threshold: the voice would be transmitted.
    pub above_threshold: bool,
}

/// Push-to-talk key in the audio tab (F100, F103, F142).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushToTalkView {
    /// Label of the chosen key, or "None".
    pub key: String,
    /// Label of the link to the "Shortcuts" tab.
    pub link: String,
    /// Link action: opens the "Shortcuts" tab, where the key
    /// is changed.
    pub intent: Intent,
    /// Instruction or problem to display (key to choose, push-to-talk
    /// unavailable).
    pub hint: Option<String>,
    /// The system refuses to read keys: the interface offers
    /// to open its settings (F103).
    pub system_settings: bool,
}

/// Zone « Tester mon micro » (F127).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MicTestView {
    /// Button label.
    pub label: String,
    /// Button action.
    pub intent: Intent,
    /// Explanation of the current step.
    pub hint: String,
}

/// Audio settings (F20, F22, F23, F99, F100, F126, F127) and interface
/// sounds (F60). Always displayed: devices, activation mode,
/// threshold and level or key; the rest is folded as long as `advanced`
/// says so (F146).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioView {
    /// Devices.
    pub devices: DevicesView,
    /// Microphone activation mode.
    pub activation: Activation,
    /// Touche de push-to-talk.
    pub push_to_talk: PushToTalkView,
    /// Advanced settings folded or open; the link label is
    /// [`Disclosure::toggle_text`], its action `Intent::ToggleAdvancedAudio`.
    pub advanced: Disclosure,
    /// Voice activation threshold.
    pub threshold: SliderView,
    /// Microphone gain.
    pub gain: SliderView,
    /// Microphone level, when the audio chain runs.
    pub level: Option<LevelView>,
    /// Noise reduction level applied: "Standard" when "Advanced" is chosen
    /// but unavailable (F126).
    pub noise_reduction: NoiseReduction,
    /// The chosen level is not the applied one: why, and how to try again,
    /// to display under the choice.
    pub noise_notice: Option<String>,
    /// Microphone test.
    pub mic_test: MicTestView,
    /// Echo cancellation enabled.
    pub echo_cancellation: bool,
    /// Closed microphone alert (F446).
    pub unheard: super::UnheardSettingsView,
    /// "Interface sounds" checkbox ticked.
    pub cues: bool,
    /// Interface sounds volume.
    pub cue_volume: SliderView,
    /// Each sound and its switches, by category (F357 to F359).
    pub sounds: Vec<super::CueCategoryView>,
}

impl AppView {
    /// Must the interface pass on the next key or the next mouse
    /// button (input of the push-to-talk key, F100, or of a
    /// shortcut, F143)?
    pub fn captures_input(&self) -> bool {
        match &self.modal {
            Some(ModalView::Settings(settings)) => match settings.as_ref() {
                SettingsView::Shortcuts(shortcuts) => shortcuts.capturing(),
                SettingsView::Audio(_)
                | SettingsView::Notifications(_)
                | SettingsView::Appearance(_)
                | SettingsView::Profile(_)
                | SettingsView::About(_) => false,
            },
            Some(
                ModalView::AddServer(_)
                | ModalView::Fingerprint(_)
                | ModalView::InviteMismatch(_)
                | ModalView::Password(_)
                | ModalView::RemoveServer(_)
                | ModalView::Admin(_)
                | ModalView::AdminToken(_)
                | ModalView::MemberCard(_)
                | ModalView::MusicCard(_)
                | ModalView::MemberPicker(_)
                | ModalView::GroupName(_)
                | ModalView::LeaveGroup(_)
                | ModalView::RemoveParticipant(_)
                | ModalView::ServerPhoto(_)
                | ModalView::OpenLink(_)
                | ModalView::WatchAgreement(_),
            )
            | None => false,
        }
    }
}

/// Settings page (F61): the displayed tab and its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsView {
    /// Audio and microphone (F62, F146).
    Audio(Box<AudioView>),
    /// Raccourcis (F142).
    Shortcuts(ShortcutsView),
    /// The system's notifications and their settings (F349).
    Notifications(Box<super::NotificationsView>),
    /// Theme and language (F161, F186).
    Appearance(Box<AppearanceView>),
    /// My profile, my status and the identity (F63, F304).
    Profile(Box<super::profile::ProfileView>),
    /// About (F147 to F149).
    About(Box<AboutView>),
}

impl SettingsView {
    /// Displayed tab.
    pub fn tab(&self) -> SettingsTab {
        match self {
            SettingsView::Audio(_) => SettingsTab::Audio,
            SettingsView::Shortcuts(_) => SettingsTab::Shortcuts,
            SettingsView::Notifications(_) => SettingsTab::Notifications,
            SettingsView::Appearance(_) => SettingsTab::Appearance,
            SettingsView::Profile(_) => SettingsTab::Profile,
            SettingsView::About(_) => SettingsTab::About,
        }
    }
}

/// Identity export and import (F03).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityView {
    /// Current public key.
    pub public_key: String,
    /// File path.
    pub path: FieldView,
    /// Warning before replacing the identity.
    pub confirm: Option<String>,
    /// Operation succeeded.
    pub message: Option<String>,
    /// Failure.
    pub error: Option<String>,
    /// Operation in progress.
    pub busy: bool,
}

/// First-start admin token (F42).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenView {
    /// Jeton saisi.
    pub token: FieldView,
    /// Refus.
    pub error: Option<String>,
    /// Expected response.
    pub busy: bool,
}
