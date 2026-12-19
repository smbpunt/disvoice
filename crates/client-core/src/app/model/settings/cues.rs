//! Interface sounds of the settings (F60, F357 to F359): the general
//! checkbox, the switches per category and per sound, saved at each change,
//! and "Listen", which plays the sound without going through the rule of
//! the sounds.

use super::super::super::command::Command;
use super::super::super::intent::CueIntent;
use super::super::AppModel;

impl AppModel {
    /// Action on the interface sounds.
    pub(in super::super) fn cues_intent(&mut self, action: CueIntent) -> Vec<Command> {
        let switches = &mut self.prefs.cues;
        match action {
            CueIntent::ToggleAll => switches.flip_enabled(),
            CueIntent::ToggleCategory(category) => switches.flip_category(category),
            CueIntent::ToggleCue(kind) => switches.flip_cue(kind),
            CueIntent::Listen(kind) => return vec![Command::ListenCue(kind)],
        }
        vec![self.save_audio()]
    }
}
