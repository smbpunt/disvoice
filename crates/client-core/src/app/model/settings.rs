//! Tabbed settings page (F61): audio settings (F20, F22, F23), activation
//! mode (F99; the key and shortcuts are in
//! [`super::shortcuts`]), noise reduction (F126), microphone test (F127),
//! interface sounds (F60, F357 to F359, in [`cues`]), folded advanced
//! settings (F146), logs (F64;
//! "About" is in [`super::about`]); the sliders are in [`sliders`]. Each setting change is validated (bounded values),
//! applied and saved.

mod cues;
mod sliders;

use super::super::audio_prefs::Disclosure;
use super::super::command::Command;
use super::super::intent::{LogLevelFilter, SettingsTab};
use super::super::panels::{DeviceList, Panel, SettingsPanel};
use super::super::states::ServerStates;
use super::AppModel;
use super::shortcuts::WatchRequest;
use crate::audio::{
    Activation, AudioError, DeviceChoice, DeviceInfo, Level, MicTestAction, MicTestPhase,
    NoiseReduction, NoiseStatus, Toggle,
};
use crate::i18n::{ErrorText, Lang, Notice, SavedFile, SettingsText, Translated};
use crate::servers::ServerId;
pub(super) use sliders::Grip;

impl AppModel {
    /// Opens the settings page on the audio tab; devices are
    /// enumerated apart. Possible without any server.
    pub(super) fn open_settings(&mut self) -> Vec<Command> {
        self.panel = Some(Panel::Settings(Box::new(SettingsPanel::new())));
        vec![Command::ListDevices]
    }

    /// Changes tab (F61); "Profile" reads my profile (F304).
    pub(super) fn show_settings_tab(
        &mut self,
        tab: SettingsTab,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.show_settings_tab_on(tab, self.selected(), states)
    }

    /// Shows `tab`; the "Profile" tab opens on `server` if it is
    /// connected (a member's card on the home, F310), otherwise on the
    /// first connected one.
    pub(super) fn show_settings_tab_on(
        &mut self,
        tab: SettingsTab,
        server: Option<ServerId>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(settings) = self.panel.as_mut().and_then(Panel::settings_mut) else {
            return Vec::new();
        };
        let left = settings.tab();
        settings.show(tab, &mut self.revisions);
        if left == SettingsTab::Appearance && tab != left {
            self.dismiss_theme_work();
        }
        if tab == SettingsTab::Profile && left != tab {
            return self.profile_opened_on(server, states);
        }
        // The launch at session start box shows the system's state (F355).
        if tab == SettingsTab::Appearance && left != tab {
            return self.read_autostart();
        }
        // The tab shows the authorization as the system says it now (F348).
        if tab == SettingsTab::Notifications && left != tab {
            return self.notifications_tab_opened();
        }
        Vec::new()
    }

    /// Log filter (F64).
    pub(super) fn filter_logs(&mut self, filter: LogLevelFilter) -> Vec<Command> {
        if let Some(logs) = self.settings_mut().and_then(SettingsPanel::logs_mut) {
            logs.filter = filter;
        }
        Vec::new()
    }

    /// Is the end of the log file being read? Only while their
    /// view is displayed under "About" (F64, F149).
    pub(crate) fn wants_logs(&self) -> bool {
        match &self.panel {
            Some(Panel::Settings(settings)) => settings.logs_shown(),
            Some(
                Panel::Admin(_)
                | Panel::Token(_)
                | Panel::MemberCard(_)
                | Panel::Music(_)
                | Panel::Group(_),
            )
            | None => false,
        }
    }

    /// Opens or folds the advanced audio settings; the state is kept from one
    /// launch to the next (F146).
    pub(super) fn toggle_advanced_audio(&mut self) -> Vec<Command> {
        self.prefs.advanced = self.prefs.advanced.toggled();
        let mut commands = vec![self.save_audio()];
        // Folded: "Test my microphone" and its stop button disappear,
        // the test stops as when the tab is left (F127).
        if self.prefs.advanced == Disclosure::Collapsed && self.mic_test != MicTestPhase::Idle {
            commands.push(Command::MicTest(MicTestAction::Cancel));
        }
        commands
    }

    /// Lines added to the log file, or the read error.
    pub(crate) fn logs_read(&mut self, lines: Result<Vec<String>, String>) {
        if let Some(logs) = self.settings_mut().and_then(SettingsPanel::logs_mut) {
            logs.read(lines);
        }
    }

    /// Result of the device enumeration (F22).
    pub(crate) fn devices_listed(
        &mut self,
        result: Result<(Vec<DeviceInfo>, Vec<DeviceInfo>), AudioError>,
    ) {
        if let Some(panel) = self.settings_mut() {
            panel.devices = match result {
                Ok((inputs, outputs)) => DeviceList::Ready { inputs, outputs },
                Err(error) => {
                    DeviceList::Failed(Translated::new(|lang| ErrorText::Audio(&error).text(lang)))
                }
            };
        }
    }

    /// Microphone level measured by the audio chain (F20).
    pub(crate) fn set_level(&mut self, level: Level) {
        self.level = Some(level);
    }

    /// Does the microphone open for the test and the live level?
    /// Only on the audio tab of the settings page.
    pub(crate) fn wants_level(&self) -> bool {
        self.settings_tab() == Some(SettingsTab::Audio)
    }

    /// What the listening must follow now: nothing outside the audio
    /// chain (`chain`), except on the "Shortcuts" tab, so that a key
    /// or shortcut chosen there is listened to, or its refusal explained,
    /// right away (F103, F142).
    pub(crate) fn inputs_wanted(&self, chain: bool) -> Option<WatchRequest> {
        let shown = self.settings_tab() == Some(SettingsTab::Shortcuts);
        (chain || shown).then(|| self.watch_request()).flatten()
    }

    /// Displayed tab, if the settings page is open.
    pub(super) fn settings_tab(&self) -> Option<SettingsTab> {
        match &self.panel {
            Some(Panel::Settings(settings)) => Some(settings.tab()),
            Some(
                Panel::Admin(_)
                | Panel::Token(_)
                | Panel::MemberCard(_)
                | Panel::Music(_)
                | Panel::Group(_),
            )
            | None => None,
        }
    }

    pub(super) fn settings_mut(&mut self) -> Option<&mut SettingsPanel> {
        self.panel.as_mut().and_then(Panel::settings_mut)
    }

    /// Microphone choice (F22).
    pub(super) fn select_input(&mut self, choice: DeviceChoice) -> Vec<Command> {
        self.prefs.audio.input = choice;
        vec![self.save_audio()]
    }

    /// Audio output choice (F22).
    pub(super) fn select_output(&mut self, choice: DeviceChoice) -> Vec<Command> {
        self.prefs.audio.output = choice;
        vec![self.save_audio()]
    }

    /// Noise reduction level (F126); chosen again, it is tried again.
    pub(super) fn set_noise_reduction(&mut self, level: NoiseReduction) -> Vec<Command> {
        let again = self.prefs.audio.noise_reduction == level;
        self.prefs.audio.noise_reduction = level;
        let mut commands = vec![self.save_audio()];
        if again {
            commands.push(Command::RetryNoiseReduction);
        }
        commands
    }

    /// Microphone activation mode (F99).
    pub(super) fn set_activation(&mut self, activation: Activation) -> Vec<Command> {
        self.prefs.audio.activation = activation;
        vec![self.save_audio()]
    }

    /// Microphone test step published by the audio chain (F127).
    pub(crate) fn mic_test_changed(&mut self, phase: MicTestPhase) {
        self.mic_test = phase;
    }

    /// Noise reduction state published by the audio chain (F126).
    pub(crate) fn noise_status_changed(&mut self, status: NoiseStatus) {
        self.noise_status = status;
    }

    /// Echo cancellation (F23).
    pub(super) fn toggle_echo_cancellation(&mut self) -> Vec<Command> {
        self.prefs.audio.echo_cancellation = flip(self.prefs.audio.echo_cancellation);
        vec![self.save_audio()]
    }

    /// A chosen device could not open: we go back to the one that
    /// works, so as not to retry endlessly (F22).
    pub(crate) fn device_refused(
        &mut self,
        input: DeviceChoice,
        output: DeviceChoice,
        error: &AudioError,
    ) -> Vec<Command> {
        self.prefs.audio.input = input;
        self.prefs.audio.output = output;
        self.audio_failed(error);
        vec![self.save_audio()]
    }

    /// A client file could not be written.
    pub(crate) fn save_failed(&mut self, file: SavedFile, error: &Translated) {
        let said = Notice::new(|lang| SettingsText::SaveFailed(file, error.text(lang).to_owned()));
        tracing::warn!("{}", said.text.text(Lang::Fr));
        self.tell(said);
    }

    /// Saving of the settings.
    pub(super) fn save_audio(&self) -> Command {
        Command::SaveAudio(Box::new(self.prefs.clone()))
    }
}

/// The other state of a checkbox.
pub(super) fn flip(toggle: Toggle) -> Toggle {
    match toggle {
        Toggle::On => Toggle::Off,
        Toggle::Off => Toggle::On,
    }
}
