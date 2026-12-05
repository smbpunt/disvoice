//! Touche de push-to-talk (F100, F103) et raccourcis du micro et du casque
//! (F143 à F145) : saisie « appuyez sur une touche », « Effacer », refus
//! d'un raccourci déjà pris par une autre ligne, ce que l'écoute du
//! système doit suivre, et l'appui sur un raccourci, qui fait l'action du
//! bouton, même sous une fenêtre modale.

use super::super::command::Command;
use super::super::intent::{Intent, KeyPress, ModifierKey, Modifiers};
use super::super::panels::settings::{Chord, ChordStep, KeyCapture, ShortcutsPanel};
use super::super::panels::{Panel, SettingsPanel};
use super::super::states::ServerStates;
use super::AppModel;
use crate::audio::Activation;
use crate::input::{
    InputBinding, InputError, KeyName, Refusals, Shortcut, ShortcutAction, ShortcutLine, WatchList,
    taken_by, taken_message,
};

/// Ce que l'écoute du système doit suivre, et la saisie dont cela vient :
/// une nouvelle saisie retente une écoute refusée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WatchRequest {
    pub(crate) list: WatchList,
    pub(crate) attempt: u64,
}

/// Refus d'une combinaison pendant la saisie du push-to-talk (F100).
const COMBINATION_REFUSED: &str = "Une seule touche, sans Ctrl, Maj, Alt ni Cmd.";

/// Touche qui annule la saisie.
const CANCEL_KEY: &str = "escape";

impl AppModel {
    /// Attend la touche de push-to-talk (F100).
    pub(super) fn start_key_capture(&mut self) -> Vec<Command> {
        if let Some(panel) = self.shortcuts_panel_mut() {
            panel.capture = KeyCapture::PushToTalk(Chord::Free);
            panel.capture_error = None;
        }
        Vec::new()
    }

    /// « Modifier » sur une ligne (F142) : attend sa touche, avec ses
    /// modificateurs pour le micro et le casque (F143).
    pub(super) fn edit_shortcut(&mut self, line: ShortcutLine) -> Vec<Command> {
        let action = match line {
            ShortcutLine::PushToTalk => return self.start_key_capture(),
            ShortcutLine::Toggle(action) => action,
        };
        if let Some(panel) = self.shortcuts_panel_mut() {
            panel.capture = KeyCapture::Shortcut(action);
            panel.capture_error = None;
        }
        Vec::new()
    }

    /// « Effacer » sur une ligne (F142) : plus de touche ni de raccourci,
    /// et plus rien à suivre pour elle.
    pub(super) fn clear_shortcut(&mut self, line: ShortcutLine) -> Vec<Command> {
        if let Some(panel) = self.shortcuts_panel_mut()
            && panel.capture.line() == Some(line)
        {
            panel.capture = KeyCapture::Idle;
            panel.capture_error = None;
        }
        match line {
            ShortcutLine::PushToTalk => self.prefs.push_to_talk = None,
            ShortcutLine::Toggle(action) => self.prefs.shortcuts.set(action, None),
        }
        // Plus aucun raccourci : plus rien à refuser.
        if ShortcutAction::ALL
            .into_iter()
            .all(|action| self.prefs.shortcuts.get(action).is_none())
        {
            self.shortcut_error = None;
        }
        vec![self.save_audio()]
    }

    /// Touche du clavier pendant la saisie : Échap annule ; sinon, touche
    /// de push-to-talk ou raccourci de la ligne en cours.
    pub(super) fn capture_key(&mut self, press: &KeyPress) -> Vec<Command> {
        let Some(panel) = self.shortcuts_panel_mut() else {
            return Vec::new();
        };
        let capture = panel.capture;
        if capture != KeyCapture::Idle && press.key.eq_ignore_ascii_case(CANCEL_KEY) {
            panel.capture = KeyCapture::Idle;
            return Vec::new();
        }
        match capture {
            KeyCapture::Idle => Vec::new(),
            KeyCapture::PushToTalk(_) => self.capture_push_to_talk_key(press),
            KeyCapture::Shortcut(action) => match KeyName::new(&press.key) {
                Ok(name) => self.capture_shortcut(action, InputBinding::Key(name), press.modifiers),
                // Touche sans nom utilisable : la saisie continue.
                Err(_) => Vec::new(),
            },
        }
    }

    /// Touche du push-to-talk : une touche appuyée avec un modificateur est
    /// une combinaison, refusée (F100).
    fn capture_push_to_talk_key(&mut self, press: &KeyPress) -> Vec<Command> {
        let Some(panel) = self.shortcuts_panel_mut() else {
            return Vec::new();
        };
        // Une touche sans modificateur prouve qu'aucun n'est tenu : l'état
        // des modificateurs vu jusqu'ici ne compte plus.
        let refused = match (press.modifiers.is_empty(), KeyName::new(&press.key)) {
            (true, Ok(name)) => return self.capture_binding(InputBinding::Key(name)),
            (false, _) => {
                panel.capture = KeyCapture::PushToTalk(Chord::Combination);
                COMBINATION_REFUSED
            }
            (true, Err(_)) => "Cette touche ne peut pas servir de push-to-talk.",
        };
        panel.capture_error = Some(refused.to_owned());
        Vec::new()
    }

    /// Bouton de souris pendant la saisie : touche de push-to-talk
    /// (modificateurs ignorés, F100), ou raccourci avec les modificateurs
    /// tenus lors du clic, même appuyés avant « Modifier » (F143).
    pub(super) fn capture_mouse(
        &mut self,
        button: crate::input::MouseButton,
        modifiers: Modifiers,
    ) -> Vec<Command> {
        match self.shortcuts_panel_mut().map(|panel| panel.capture) {
            Some(KeyCapture::PushToTalk(_)) => self.capture_binding(InputBinding::Mouse(button)),
            Some(KeyCapture::Shortcut(action)) => {
                self.capture_shortcut(action, InputBinding::Mouse(button), modifiers)
            }
            Some(KeyCapture::Idle) | None => Vec::new(),
        }
    }

    /// Modificateurs tenus pendant la saisie. Push-to-talk : un
    /// modificateur relâché seul devient la touche, une combinaison
    /// relâchée est refusée (F100). Raccourci : seuls, ils ne font pas un
    /// raccourci (F143) ; la touche ou le clic les apporte.
    pub(super) fn modifiers_changed(&mut self, held: &[ModifierKey]) -> Vec<Command> {
        let Some(panel) = self.shortcuts_panel_mut() else {
            return Vec::new();
        };
        let chord = match panel.capture {
            KeyCapture::Idle | KeyCapture::Shortcut(_) => return Vec::new(),
            KeyCapture::PushToTalk(chord) => chord,
        };
        match chord.next(held) {
            ChordStep::Pending(next) => panel.capture = KeyCapture::PushToTalk(next),
            ChordStep::Refused => {
                panel.capture = KeyCapture::PushToTalk(Chord::Free);
                panel.capture_error = Some(COMBINATION_REFUSED.to_owned());
            }
            ChordStep::Chosen(key) => match KeyName::new(key.key_name()) {
                Ok(name) => return self.capture_binding(InputBinding::Key(name)),
                Err(error) => tracing::warn!("nom de modificateur refusé : {error}"),
            },
        }
        Vec::new()
    }

    /// Touche ou bouton choisi pour le push-to-talk (F100) ; refusé s'il
    /// est déjà le raccourci d'une autre ligne (F145).
    pub(super) fn capture_binding(&mut self, binding: InputBinding) -> Vec<Command> {
        let taken = taken_by(
            ShortcutLine::PushToTalk,
            &binding,
            Modifiers::NONE,
            self.prefs.push_to_talk.as_ref(),
            &self.prefs.shortcuts,
        );
        match self.shortcuts_panel_mut() {
            Some(panel) if matches!(panel.capture, KeyCapture::PushToTalk(_)) => {
                if let Some(line) = taken {
                    panel.capture = KeyCapture::PushToTalk(Chord::Free);
                    panel.capture_error = Some(taken_message(line));
                    return Vec::new();
                }
                panel.capture = KeyCapture::Idle;
                panel.capture_error = None;
            }
            Some(_) | None => return Vec::new(),
        }
        self.prefs.push_to_talk = Some(binding);
        // Nouvelle saisie : l'écoute est retentée, même pour une touche
        // refusée ; l'erreur ne s'efface que sur une écoute réussie.
        self.input_attempt += 1;
        vec![self.save_audio()]
    }

    /// Raccourci saisi pour le micro ou le casque (F143) ; un modificateur
    /// seul ou quatre modificateurs ne terminent pas la saisie, un
    /// raccourci déjà pris par une autre ligne est refusé (F145).
    fn capture_shortcut(
        &mut self,
        action: ShortcutAction,
        key: InputBinding,
        modifiers: Modifiers,
    ) -> Vec<Command> {
        let Ok(shortcut) = Shortcut::new(key, modifiers) else {
            return Vec::new();
        };
        let line = ShortcutLine::Toggle(action);
        let taken = taken_by(
            line,
            shortcut.key(),
            shortcut.modifiers(),
            self.prefs.push_to_talk.as_ref(),
            &self.prefs.shortcuts,
        );
        let Some(panel) = self.shortcuts_panel_mut() else {
            return Vec::new();
        };
        if let Some(other) = taken {
            panel.capture_error = Some(taken_message(other));
            return Vec::new();
        }
        panel.capture = KeyCapture::Idle;
        panel.capture_error = None;
        self.prefs.shortcuts.set(action, Some(shortcut));
        self.input_attempt += 1;
        vec![self.save_audio()]
    }

    /// Ce que l'écoute doit suivre : la touche de push-to-talk en
    /// push-to-talk, une fois choisie, et les raccourcis non effacés.
    pub(crate) fn watch_request(&self) -> Option<WatchRequest> {
        let push_to_talk = match self.prefs.audio.activation {
            Activation::PushToTalk => self.prefs.push_to_talk.clone(),
            Activation::Voice => None,
        };
        let list = WatchList {
            push_to_talk,
            mic: self.prefs.shortcuts.mic.clone(),
            deafen: self.prefs.shortcuts.deafen.clone(),
        };
        (!list.is_empty()).then_some(WatchRequest {
            list,
            attempt: self.input_attempt,
        })
    }

    /// Résultat d'une écoute de `list` (F103) : le push-to-talk est
    /// expliqué comme avant ; un refus des raccourcis est gardé pour
    /// l'onglet « Raccourcis ».
    pub(crate) fn inputs_watched(&mut self, list: &WatchList, refusals: &Refusals) {
        let refused = |line| {
            refusals
                .iter()
                .find(|(refused, _)| *refused == line)
                .map(|(_, error)| error.clone())
        };
        if list.push_to_talk.is_some() {
            self.input_watched(refused(ShortcutLine::PushToTalk).map_or(Ok(()), Err));
        }
        if list.shortcuts().next().is_some() {
            let error = list
                .shortcuts()
                .find_map(|(action, _)| refused(ShortcutLine::Toggle(action)));
            if let Some(error) = &error {
                tracing::warn!("raccourcis globaux indisponibles : {error}");
            }
            self.shortcut_error = error;
        } else {
            self.shortcut_error = None;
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

    /// Appui sur un raccourci global (F145) : l'action du bouton, avec ses
    /// règles (micro coupé par un admin…). Choix assumé : contrairement au
    /// bouton, refusé sous une fenêtre modale, le raccourci ne passe pas
    /// par `accepts` et agit quelle que soit la fenêtre ouverte, car il
    /// sert depuis une autre application (un jeu). Pendant une saisie, la
    /// touche appuyée est la saisie, pas l'action.
    pub(crate) fn shortcut_pressed(
        &mut self,
        action: ShortcutAction,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.capture_line().is_some() {
            return Vec::new();
        }
        let intent = match action {
            ShortcutAction::ToggleMic => Intent::ToggleMic,
            ShortcutAction::ToggleDeafen => Intent::ToggleDeafen,
        };
        self.dispatch(intent, states)
    }

    /// Ligne en cours de saisie, s'il y en a une.
    pub(crate) fn capture_line(&self) -> Option<ShortcutLine> {
        match &self.panel {
            Some(Panel::Settings(settings)) => settings.capture_line(),
            Some(Panel::Admin(_) | Panel::Token(_) | Panel::User(_)) | None => None,
        }
    }

    fn shortcuts_panel_mut(&mut self) -> Option<&mut ShortcutsPanel> {
        self.settings_mut().and_then(SettingsPanel::shortcuts_mut)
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
