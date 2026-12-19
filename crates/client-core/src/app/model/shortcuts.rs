//! Push-to-talk key (F100, F103) and microphone and headset shortcuts
//! (F143 to F145): "press a key" input, "Clear", refusal
//! of a shortcut already taken by another row, what the system
//! listening must follow, and the press of a shortcut, which does the button's
//! action, even under a modal window.

use super::super::command::Command;
use super::super::intent::{Intent, KeyPress, ModifierKey, Modifiers};
use super::super::panels::settings::{Chord, ChordStep, KeyCapture, ShortcutsPanel};
use super::super::panels::{Panel, SettingsPanel};
use super::super::states::ServerStates;
use super::AppModel;
use crate::audio::Activation;
use crate::i18n::{SettingsLabel, SettingsText, Translated};
use crate::input::{
    InputBinding, InputError, KeyName, Refusals, Shortcut, ShortcutAction, ShortcutLine, WatchList,
    taken_by, taken_text,
};

/// What the system listening must follow, and the input it comes from:
/// a new input retries a refused listening.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WatchRequest {
    pub(crate) list: WatchList,
    pub(crate) attempt: u64,
}

/// Key that cancels the input.
const CANCEL_KEY: &str = "escape";

impl AppModel {
    /// Waits for the push-to-talk key (F100).
    pub(super) fn start_key_capture(&mut self) -> Vec<Command> {
        if let Some(panel) = self.shortcuts_panel_mut() {
            panel.capture = KeyCapture::PushToTalk(Chord::Free);
            panel.capture_error = None;
        }
        Vec::new()
    }

    /// "Edit" on a row (F142): waits for its key, with its
    /// modifiers for the microphone and headset (F143).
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

    /// "Clear" on a row (F142): no key or shortcut any more,
    /// and nothing more to follow for it.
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
        // No shortcut any more: nothing more to refuse.
        if ShortcutAction::ALL
            .into_iter()
            .all(|action| self.prefs.shortcuts.get(action).is_none())
        {
            self.shortcut_error = None;
        }
        vec![self.save_audio()]
    }

    /// Keyboard key during input: Esc cancels; otherwise, push-to-talk key
    /// or shortcut of the current row.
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
                // Key without a usable name: the input continues.
                Err(_) => Vec::new(),
            },
        }
    }

    /// Push-to-talk key: a key pressed with a modifier is
    /// a combination, refused (F100).
    fn capture_push_to_talk_key(&mut self, press: &KeyPress) -> Vec<Command> {
        let Some(panel) = self.shortcuts_panel_mut() else {
            return Vec::new();
        };
        // A key without a modifier proves that none is held: the modifier
        // state seen so far no longer counts.
        let refused = match (press.modifiers.is_empty(), KeyName::new(&press.key)) {
            (true, Ok(name)) => return self.capture_binding(InputBinding::Key(name)),
            (false, _) => {
                panel.capture = KeyCapture::PushToTalk(Chord::Combination);
                SettingsLabel::CombinationRefused
            }
            (true, Err(_)) => SettingsLabel::KeyRefused,
        };
        panel.capture_error = Some(Translated::new(|lang| refused.text(lang).to_owned()));
        Vec::new()
    }

    /// Mouse button during input: push-to-talk key
    /// (modifiers ignored, F100), or shortcut with the modifiers
    /// held at the click, even pressed before "Edit" (F143).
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

    /// Modifiers held during input. Push-to-talk: a
    /// modifier released alone becomes the key, a released
    /// combination is refused (F100). Shortcut: alone, they do not make a
    /// shortcut (F143); the key or the click brings them.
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
                panel.capture_error = Some(Translated::new(|lang| {
                    SettingsLabel::CombinationRefused.text(lang).to_owned()
                }));
            }
            ChordStep::Chosen(key) => match KeyName::new(key.key_name()) {
                Ok(name) => return self.capture_binding(InputBinding::Key(name)),
                Err(error) => tracing::warn!("modifier name refused: {error}"),
            },
        }
        Vec::new()
    }

    /// Key or button chosen for push-to-talk (F100); refused if it
    /// is already the shortcut of another row (F145).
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
                    panel.capture_error = Some(Translated::new(|lang| taken_text(line, lang)));
                    return Vec::new();
                }
                panel.capture = KeyCapture::Idle;
                panel.capture_error = None;
            }
            Some(_) | None => return Vec::new(),
        }
        self.prefs.push_to_talk = Some(binding);
        // New input: listening is retried, even for a refused
        // key; the error only clears on a successful listening.
        self.input_attempt += 1;
        vec![self.save_audio()]
    }

    /// Shortcut entered for the microphone or the headset (F143); a modifier
    /// alone or four modifiers do not end the input, a
    /// shortcut already taken by another row is refused (F145).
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
            panel.capture_error = Some(Translated::new(|lang| taken_text(other, lang)));
            return Vec::new();
        }
        panel.capture = KeyCapture::Idle;
        panel.capture_error = None;
        self.prefs.shortcuts.set(action, Some(shortcut));
        self.input_attempt += 1;
        vec![self.save_audio()]
    }

    /// What the listening must follow: the push-to-talk key in
    /// push-to-talk, once chosen, and the shortcuts not cleared.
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

    /// Result of a listen to `list` (F103): push-to-talk is
    /// explained as before; a refusal of the shortcuts is kept for
    /// the "Shortcuts" tab.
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

    /// Result of the key listening (F103): without it, push-to-talk
    /// is unavailable, voice activation remains possible.
    pub(crate) fn input_watched(&mut self, result: Result<(), InputError>) {
        match result {
            Ok(()) => self.input_error = None,
            Err(error) => {
                self.notice = Some(Translated::new(|lang| {
                    SettingsText::InputProblem(error.clone()).text(lang)
                }));
                self.input_error = Some(error);
            }
        }
    }

    /// Press of a global shortcut (F145): the button's action, with its
    /// rules (microphone cut by an admin...). Deliberate choice: unlike the
    /// button, refused under a modal window, the shortcut does not go through
    /// `accepts` and acts whatever window is open, because it
    /// is used from another application (a game). During an input, the
    /// key pressed is the input, not the action.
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

    /// Row being entered, if there is one.
    pub(crate) fn capture_line(&self) -> Option<ShortcutLine> {
        match &self.panel {
            Some(Panel::Settings(settings)) => settings.capture_line(),
            Some(Panel::Admin(_) | Panel::Token(_) | Panel::MemberCard(_) | Panel::Group(_))
            | None => None,
        }
    }

    fn shortcuts_panel_mut(&mut self) -> Option<&mut ShortcutsPanel> {
        self.settings_mut().and_then(SettingsPanel::shortcuts_mut)
    }
}
