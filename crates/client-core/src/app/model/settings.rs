//! Page de réglages à onglets (F61) : réglages audio (F20, F22, F23), mode
//! d'activation et touche de push-to-talk (F99, F100), réduction de bruit
//! (F126), test du micro (F127), sons d'interface (F60), journaux (F64) ;
//! et volume par utilisateur (F24). Chaque changement de réglage est validé
//! (valeurs bornées), appliqué et enregistré.

use super::super::command::Command;
use super::super::intent::{
    KeyPress, LogLevelFilter, ModifierKey, Modifiers, SettingsTab, Slider, Step,
};
use super::super::panels::settings::{AudioPanel, Chord, ChordStep, KeyCapture};
use super::super::panels::{DeviceList, Panel, SettingsPanel};
use super::super::sliders;
use super::AppModel;
use crate::audio::{
    Activation, AudioError, CueVolume, DeviceChoice, DeviceInfo, InputBinding, InputError, KeyName,
    Level, MicGain, MicTestPhase, NoiseReduction, NoiseStatus, Toggle, UserVolume, VoiceThreshold,
};

/// Touche de push-to-talk à suivre, et la saisie dont elle vient : une
/// nouvelle saisie retente une écoute refusée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyRequest {
    pub(crate) binding: InputBinding,
    pub(crate) attempt: u64,
}

/// Refus d'une combinaison pendant la saisie (F100).
const COMBINATION_REFUSED: &str = "Une seule touche, sans Ctrl, Maj, Alt ni Cmd.";

/// Touche qui annule la saisie de la touche de push-to-talk.
const CANCEL_KEY: &str = "escape";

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
            Slider::ShareVolume => Some(f32::from(self.prefs.audio.share_volume.percent())),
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
            Slider::ShareVolume => match UserVolume::from_percent(percent(value)) {
                Ok(volume) => self.prefs.audio.share_volume = volume,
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

    /// Attend la touche de push-to-talk (F100).
    pub(super) fn start_key_capture(&mut self) -> Vec<Command> {
        if let Some(audio) = self.audio_panel_mut() {
            audio.capture = KeyCapture::Waiting(Chord::Free);
            audio.capture_error = None;
        }
        Vec::new()
    }

    /// Touche du clavier pendant la saisie : Échap annule, une touche
    /// appuyée avec un modificateur est une combinaison, refusée (F100).
    pub(super) fn capture_key(&mut self, press: &KeyPress) -> Vec<Command> {
        let Some(audio) = self.audio_panel_mut() else {
            return Vec::new();
        };
        if !matches!(audio.capture, KeyCapture::Waiting(_)) {
            return Vec::new();
        }
        if press.key.eq_ignore_ascii_case(CANCEL_KEY) {
            audio.capture = KeyCapture::Idle;
            return Vec::new();
        }
        // Une touche sans modificateur prouve qu'aucun n'est tenu : l'état
        // des modificateurs vu jusqu'ici ne compte plus.
        let refused = match (press.modifiers, KeyName::new(&press.key)) {
            (Modifiers::None, Ok(name)) => return self.capture_binding(InputBinding::Key(name)),
            (Modifiers::Held, _) => {
                audio.capture = KeyCapture::Waiting(Chord::Combination);
                COMBINATION_REFUSED
            }
            (Modifiers::None, Err(_)) => "Cette touche ne peut pas servir de push-to-talk.",
        };
        audio.capture_error = Some(refused.to_owned());
        Vec::new()
    }

    /// Modificateurs tenus pendant la saisie : un modificateur relâché seul
    /// devient la touche, une combinaison relâchée est refusée (F100).
    pub(super) fn modifiers_changed(&mut self, held: &[ModifierKey]) -> Vec<Command> {
        let Some(audio) = self.audio_panel_mut() else {
            return Vec::new();
        };
        let KeyCapture::Waiting(chord) = audio.capture else {
            return Vec::new();
        };
        match chord.next(held) {
            ChordStep::Pending(next) => audio.capture = KeyCapture::Waiting(next),
            ChordStep::Refused => {
                audio.capture = KeyCapture::Waiting(Chord::Free);
                audio.capture_error = Some(COMBINATION_REFUSED.to_owned());
            }
            ChordStep::Chosen(key) => match KeyName::new(key.key_name()) {
                Ok(name) => return self.capture_binding(InputBinding::Key(name)),
                Err(error) => tracing::warn!("nom de modificateur refusé : {error}"),
            },
        }
        Vec::new()
    }

    /// Touche ou bouton choisi pendant la saisie (F100).
    pub(super) fn capture_binding(&mut self, binding: InputBinding) -> Vec<Command> {
        match self.audio_panel_mut() {
            Some(audio) if matches!(audio.capture, KeyCapture::Waiting(_)) => {
                audio.capture = KeyCapture::Idle;
                audio.capture_error = None;
            }
            Some(_) | None => return Vec::new(),
        }
        self.prefs.push_to_talk = Some(binding);
        // Nouvelle saisie : l'écoute est retentée, même pour une touche
        // refusée ; l'erreur ne s'efface que sur une écoute réussie.
        self.input_attempt += 1;
        vec![self.save_audio()]
    }

    /// Touche à suivre : en push-to-talk, une fois la touche choisie.
    pub(crate) fn key_request(&self) -> Option<KeyRequest> {
        match self.prefs.audio.activation {
            Activation::PushToTalk => self.prefs.push_to_talk.clone().map(|binding| KeyRequest {
                binding,
                attempt: self.input_attempt,
            }),
            Activation::Voice => None,
        }
    }

    /// Résultat de l'écoute de la touche (F103) : sans elle, le
    /// push-to-talk est indisponible, l'activation vocale reste possible.
    pub(crate) fn input_watched(&mut self, result: Result<(), InputError>) {
        match result {
            Ok(()) => self.input_error = None,
            Err(error) => {
                self.notice = Some(input_problem(&error));
                self.input_error = Some(error);
            }
        }
    }

    /// Étape du test du micro publiée par la chaîne audio (F127).
    pub(crate) fn mic_test_changed(&mut self, phase: MicTestPhase) {
        self.mic_test = phase;
    }

    /// État de la réduction de bruit publié par la chaîne audio (F126).
    pub(crate) fn noise_status_changed(&mut self, status: NoiseStatus) {
        self.noise_status = status;
    }

    fn audio_panel_mut(&mut self) -> Option<&mut AudioPanel> {
        self.settings_mut().and_then(SettingsPanel::audio_mut)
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

/// Phrase unique qui explique un refus de l'écoute de la touche (F103),
/// pour le bandeau comme pour l'onglet audio.
pub(crate) fn input_problem(error: &InputError) -> String {
    let cause = match error {
        InputError::Unavailable => "pas d'écoute des touches sur ce système",
        InputError::PermissionDenied => {
            // F103 : ce qu'il faut faire, puis réessayer par une saisie.
            return "Push-to-talk indisponible : le système n'autorise pas Disvoice à lire les \
                    touches. Autorisez-le dans les réglages du système (Confidentialité et \
                    sécurité, Surveillance des saisies), puis choisissez de nouveau la touche. \
                    L'activation vocale reste utilisable."
                .to_owned();
        }
        InputError::InvalidKey => "touche invalide, choisissez-en une autre",
    };
    format!("Push-to-talk indisponible ({cause}). L'activation vocale reste utilisable.")
}
