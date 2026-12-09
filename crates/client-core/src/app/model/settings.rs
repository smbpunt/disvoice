//! Page de réglages à onglets (F61) : réglages audio (F20, F22, F23), mode
//! d'activation (F99 ; la touche et les raccourcis sont dans
//! [`super::shortcuts`]), réduction de bruit (F126), test du micro (F127),
//! sons d'interface (F60), réglages avancés repliés (F146), journaux (F64 ;
//! « À propos » est dans [`super::about`]) ; et volume par utilisateur
//! (F24). Chaque changement de réglage est validé (valeurs bornées),
//! appliqué et enregistré.

use super::super::audio_prefs::Disclosure;
use super::super::command::Command;
use super::super::intent::{LogLevelFilter, SettingsTab, Slider, TrackPoint};
use super::super::panels::{DeviceList, Panel, SettingsPanel};
use super::super::sliders;
use super::super::voice_volume::VoiceVolume;
use super::AppModel;
use super::shortcuts::WatchRequest;
use crate::audio::{
    Activation, AudioError, CueVolume, DeviceChoice, DeviceInfo, Level, MicGain, MicTestAction,
    MicTestPhase, NoiseReduction, NoiseStatus, Toggle, UserVolume, VoiceThreshold,
};
use crate::i18n::{ErrorText, Lang, SavedFile, SettingsText, Translated};

/// Curseur tenu pendant un clic ou un glisser (R6) et sa valeur à
/// l'appui : l'enregistrement attend le relâchement.
#[derive(Debug, Clone, Copy)]
pub(super) struct Grip {
    slider: Slider,
    start: f32,
}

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

    /// Lit-on la fin du fichier des journaux ? Seulement pendant que leur
    /// vue est affichée sous « À propos » (F64, F149).
    pub(crate) fn wants_logs(&self) -> bool {
        match &self.panel {
            Some(Panel::Settings(settings)) => settings.logs_shown(),
            Some(Panel::Admin(_) | Panel::Token(_) | Panel::User(_)) | None => false,
        }
    }

    /// Ouvre ou replie les réglages audio avancés ; l'état est gardé d'un
    /// lancement à l'autre (F146).
    pub(super) fn toggle_advanced_audio(&mut self) -> Vec<Command> {
        self.prefs.advanced = self.prefs.advanced.toggled();
        let mut commands = vec![self.save_audio()];
        // Replié : « Tester mon micro » et son bouton d'arrêt disparaissent,
        // le test s'arrête comme à la sortie de l'onglet (F127).
        if self.prefs.advanced == Disclosure::Collapsed && self.mic_test != MicTestPhase::Idle {
            commands.push(Command::MicTest(MicTestAction::Cancel));
        }
        commands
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
                Err(error) => {
                    DeviceList::Failed(Translated::new(|lang| ErrorText::Audio(&error).text(lang)))
                }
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

    /// Ce que l'écoute doit suivre maintenant : rien hors de la chaîne
    /// audio (`chain`), sauf sur l'onglet « Raccourcis », pour qu'une touche
    /// ou un raccourci choisi là soit écouté, ou son refus expliqué, tout de
    /// suite (F103, F142).
    pub(crate) fn inputs_wanted(&self, chain: bool) -> Option<WatchRequest> {
        let shown = self.settings_tab() == Some(SettingsTab::Shortcuts);
        (chain || shown).then(|| self.watch_request()).flatten()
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
            Slider::ShareVolume => Some(f32::from(self.prefs.audio.share_volume.percent())),
            Slider::VoiceVolume => Some(f32::from(self.prefs.voice_volume.percent())),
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

    /// Clic ou glisser sur la barre d'un curseur (R6) : la valeur sous ce
    /// point s'applique tout de suite (le son suit), sans être enregistrée.
    /// Le premier point d'un appui retient la valeur de départ ; un autre
    /// curseur resté tenu (relâchement perdu) est d'abord enregistré.
    pub(super) fn slide(&mut self, slider: Slider, point: TrackPoint) -> Vec<Command> {
        let Some(current) = self.slider_value(slider) else {
            return Vec::new();
        };
        let mut commands = Vec::new();
        if self.grip.map(|grip| grip.slider) != Some(slider) {
            commands = self.release_grip();
            self.grip = Some(Grip {
                slider,
                start: current,
            });
        }
        let value = sliders::value_at(slider, point);
        if value != current {
            self.set_slider(slider, value);
        }
        commands
    }

    /// Bouton relâché (R6) : une seule écriture, avec la dernière valeur,
    /// si elle diffère de celle de l'appui.
    pub(super) fn release_slider(&mut self, slider: Slider) -> Vec<Command> {
        match self.grip {
            Some(grip) if grip.slider == slider => self.release_grip(),
            Some(_) | None => Vec::new(),
        }
    }

    fn release_grip(&mut self) -> Vec<Command> {
        let Some(grip) = self.grip.take() else {
            return Vec::new();
        };
        if self.slider_value(grip.slider) == Some(grip.start) {
            Vec::new()
        } else {
            vec![self.save_audio()]
        }
    }

    /// Place un curseur, sans l'enregistrer ; une valeur hors bornes est
    /// ignorée.
    fn set_slider(&mut self, slider: Slider, value: f32) {
        match slider {
            Slider::Threshold => {
                if let Ok(threshold) = VoiceThreshold::from_dbfs(value) {
                    self.prefs.audio.threshold = threshold;
                }
            }
            Slider::Gain => {
                if let Ok(gain) = MicGain::from_db(value) {
                    self.prefs.audio.gain = gain;
                }
            }
            Slider::CueVolume => {
                if let Ok(volume) = CueVolume::from_percent(percent(value)) {
                    self.prefs.audio.cue_volume = volume;
                }
            }
            Slider::ShareVolume => {
                if let Ok(volume) = UserVolume::from_percent(percent(value)) {
                    self.prefs.audio.share_volume = volume;
                }
            }
            Slider::VoiceVolume => {
                if let Ok(volume) = VoiceVolume::from_percent(percent(value)) {
                    self.prefs.voice_volume = volume;
                }
            }
            Slider::UserVolume(user) => {
                let Some(Panel::User(card)) = &self.panel else {
                    return;
                };
                let Some(address) = self
                    .slot(card.server)
                    .map(|slot| slot.saved.address.clone())
                else {
                    return;
                };
                if let Ok(volume) = UserVolume::from_percent(percent(value))
                    && card.user == user
                {
                    self.prefs.set_volume(&address, user, volume);
                }
            }
        }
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

    /// Niveau de réduction de bruit (F126).
    pub(super) fn set_noise_reduction(&mut self, level: NoiseReduction) -> Vec<Command> {
        self.prefs.audio.noise_reduction = level;
        vec![self.save_audio()]
    }

    /// Mode d'activation du micro (F99).
    pub(super) fn set_activation(&mut self, activation: Activation) -> Vec<Command> {
        self.prefs.audio.activation = activation;
        vec![self.save_audio()]
    }

    /// Étape du test du micro publiée par la chaîne audio (F127).
    pub(crate) fn mic_test_changed(&mut self, phase: MicTestPhase) {
        self.mic_test = phase;
    }

    /// État de la réduction de bruit publié par la chaîne audio (F126).
    pub(crate) fn noise_status_changed(&mut self, status: NoiseStatus) {
        self.noise_status = status;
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
    pub(crate) fn save_failed(&mut self, file: SavedFile, error: &Translated) {
        let text = Translated::new(|lang| {
            SettingsText::SaveFailed(file, error.text(lang).to_owned()).text(lang)
        });
        tracing::warn!("{}", text.text(Lang::Fr));
        self.notice = Some(text);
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
