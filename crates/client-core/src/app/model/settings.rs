//! Page de réglages à onglets (F61) : réglages audio (F20, F22, F23), sons
//! d'interface (F60), journaux (F64) ; et volume par utilisateur (F24).
//! Chaque changement de réglage est validé (valeurs bornées), appliqué et
//! enregistré.

use super::super::command::Command;
use super::super::intent::{LogLevelFilter, SettingsTab, Slider, Step};
use super::super::panels::{DeviceList, Panel, SettingsPanel};
use super::super::sliders;
use super::AppModel;
use crate::audio::{
    AudioError, CueVolume, DeviceChoice, DeviceInfo, Level, MicGain, Toggle, UserVolume,
    VoiceThreshold,
};

impl AppModel {
    /// Ouvre la page de réglages sur l'onglet audio ; les périphériques sont
    /// énumérés à part. Possible sans aucun serveur.
    pub(super) fn open_settings(&mut self) -> Vec<Command> {
        self.panel = Some(Panel::Settings(Box::new(SettingsPanel::new())));
        vec![Command::ListDevices]
    }

    /// Change d'onglet (F61).
    pub(super) fn show_settings_tab(&mut self, tab: SettingsTab) -> Vec<Command> {
        if let Some(settings) = self.panel.as_mut().and_then(Panel::settings_mut) {
            settings.show(tab, &mut self.revisions);
        }
        Vec::new()
    }

    /// Filtre des journaux (F64).
    pub(super) fn filter_logs(&mut self, filter: LogLevelFilter) -> Vec<Command> {
        if let Some(logs) = self.settings_mut().and_then(SettingsPanel::logs_mut) {
            logs.filter = filter;
        }
        Vec::new()
    }

    /// Lit-on la fin du fichier des journaux ? Seulement pendant que
    /// l'onglet « Journaux » est affiché (F64).
    pub(crate) fn wants_logs(&self) -> bool {
        self.settings_tab() == Some(SettingsTab::Logs)
    }

    /// Lignes ajoutées au fichier des journaux, ou l'erreur de lecture.
    pub(crate) fn logs_read(&mut self, lines: Result<Vec<String>, String>) {
        if let Some(logs) = self.settings_mut().and_then(SettingsPanel::logs_mut) {
            logs.read(lines);
        }
    }

    /// Résultat de l'énumération des périphériques (F22).
    pub(crate) fn devices_listed(
        &mut self,
        result: Result<(Vec<DeviceInfo>, Vec<DeviceInfo>), AudioError>,
    ) {
        if let Some(panel) = self.settings_mut() {
            panel.devices = match result {
                Ok((inputs, outputs)) => DeviceList::Ready { inputs, outputs },
                Err(error) => DeviceList::Failed(error.to_string()),
            };
        }
    }

    /// Niveau du micro mesuré par la chaîne audio (F20).
    pub(crate) fn set_level(&mut self, level: Level) {
        self.level = Some(level);
    }

    /// Le micro s'ouvre-t-il pour le test et le niveau en direct ?
    /// Seulement sur l'onglet audio de la page de réglages.
    pub(crate) fn wants_level(&self) -> bool {
        self.settings_tab() == Some(SettingsTab::Audio)
    }

    /// Onglet affiché, si la page de réglages est ouverte.
    fn settings_tab(&self) -> Option<SettingsTab> {
        match &self.panel {
            Some(Panel::Settings(settings)) => Some(settings.tab()),
            Some(Panel::Admin(_) | Panel::Token(_) | Panel::User(_)) | None => None,
        }
    }

    pub(super) fn settings_mut(&mut self) -> Option<&mut SettingsPanel> {
        self.panel.as_mut().and_then(Panel::settings_mut)
    }

    /// Valeur actuelle d'un curseur ; `None` pour un utilisateur sans fiche
    /// ouverte.
    pub(crate) fn slider_value(&self, slider: Slider) -> Option<f32> {
        match slider {
            Slider::Threshold => Some(self.prefs.audio.threshold.dbfs()),
            Slider::Gain => Some(self.prefs.audio.gain.db()),
            Slider::CueVolume => Some(f32::from(self.prefs.audio.cue_volume.percent())),
            Slider::UserVolume(user) => {
                let Some(Panel::User(card)) = &self.panel else {
                    return None;
                };
                let slot = self.slot(card.server)?;
                (card.user == user)
                    .then(|| f32::from(self.prefs.volume(&slot.saved.address, user).percent()))
            }
        }
    }

    /// Avance un curseur d'un pas.
    pub(super) fn nudge(&mut self, slider: Slider, step: Step) -> Vec<Command> {
        match self.slider_value(slider) {
            Some(value) => self.set_slider(slider, sliders::nudged(slider, value, step)),
            None => Vec::new(),
        }
    }

    /// Place un curseur ; une valeur hors bornes est ignorée.
    pub(super) fn set_slider(&mut self, slider: Slider, value: f32) -> Vec<Command> {
        match slider {
            Slider::Threshold => match VoiceThreshold::from_dbfs(value) {
                Ok(threshold) => self.prefs.audio.threshold = threshold,
                Err(_) => return Vec::new(),
            },
            Slider::Gain => match MicGain::from_db(value) {
                Ok(gain) => self.prefs.audio.gain = gain,
                Err(_) => return Vec::new(),
            },
            Slider::CueVolume => match CueVolume::from_percent(percent(value)) {
                Ok(volume) => self.prefs.audio.cue_volume = volume,
                Err(_) => return Vec::new(),
            },
            Slider::UserVolume(user) => {
                let Some(Panel::User(card)) = &self.panel else {
                    return Vec::new();
                };
                let Some(address) = self
                    .slot(card.server)
                    .map(|slot| slot.saved.address.clone())
                else {
                    return Vec::new();
                };
                match UserVolume::from_percent(percent(value)) {
                    Ok(volume) if card.user == user => {
                        self.prefs.set_volume(&address, user, volume);
                    }
                    Ok(_) | Err(_) => return Vec::new(),
                }
            }
        }
        vec![self.save_audio()]
    }

    /// Choix du micro (F22).
    pub(super) fn select_input(&mut self, choice: DeviceChoice) -> Vec<Command> {
        self.prefs.audio.input = choice;
        vec![self.save_audio()]
    }

    /// Choix de la sortie audio (F22).
    pub(super) fn select_output(&mut self, choice: DeviceChoice) -> Vec<Command> {
        self.prefs.audio.output = choice;
        vec![self.save_audio()]
    }

    /// Réduction de bruit (F23).
    pub(super) fn toggle_noise_suppression(&mut self) -> Vec<Command> {
        self.prefs.audio.noise_suppression = flip(self.prefs.audio.noise_suppression);
        vec![self.save_audio()]
    }

    /// Annulation d'écho (F23).
    pub(super) fn toggle_echo_cancellation(&mut self) -> Vec<Command> {
        self.prefs.audio.echo_cancellation = flip(self.prefs.audio.echo_cancellation);
        vec![self.save_audio()]
    }

    /// Case « Sons d'interface » (F60).
    pub(super) fn toggle_cues(&mut self) -> Vec<Command> {
        self.prefs.audio.cues = flip(self.prefs.audio.cues);
        vec![self.save_audio()]
    }

    /// Un périphérique choisi n'a pas pu s'ouvrir : on revient à celui qui
    /// marche, pour ne pas réessayer sans fin (F22).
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

    /// Un fichier du client n'a pas pu être écrit.
    pub(crate) fn save_failed(&mut self, what: &str, error: &str) {
        tracing::warn!("{what} : {error}");
        self.notice = Some(format!("{what} : {error}"));
    }

    /// Enregistrement des réglages.
    pub(super) fn save_audio(&self) -> Command {
        Command::SaveAudio(Box::new(self.prefs.clone()))
    }
}

/// Pourcentage d'un curseur ; l'arrondi d'une valeur déjà bornée par la
/// course tient dans un `u16`, la validation est faite par l'appelant.
fn percent(value: f32) -> u16 {
    value.round().clamp(0.0, f32::from(u16::MAX)) as u16
}

fn flip(toggle: Toggle) -> Toggle {
    match toggle {
        Toggle::On => Toggle::Off,
        Toggle::Off => Toggle::On,
    }
}
