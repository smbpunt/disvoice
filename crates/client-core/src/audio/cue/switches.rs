//! Switches of the interface sounds (F60, F357, F358): the "Interface
//! sounds" checkbox, then one switch per category and per sound, kept in
//! `audio.json`. Everything is on by default: only the categories and
//! sounds switched off are listed. The audio engine does not keep them:
//! only the model's rule reads them (`cue_allowed`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{CueCategory, CueKind};
use crate::audio::Toggle;

/// Switches of the sounds. A category switched off mutes its sounds
/// without touching their own switches: switched back on, each sound finds
/// its setting again (F358).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) struct CueSwitches {
    /// "Interface sounds" checkbox (F60).
    enabled: Toggle,
    /// Categories switched off.
    muted_categories: BTreeSet<CueCategory>,
    /// Sounds switched off, whatever their category.
    muted_cues: BTreeSet<CueKind>,
}

impl CueSwitches {
    /// "Interface sounds" checkbox.
    pub(crate) fn enabled(&self) -> Toggle {
        self.enabled
    }

    /// Switch of a category.
    pub(crate) fn category(&self, category: CueCategory) -> Toggle {
        toggle(!self.muted_categories.contains(&category))
    }

    /// Switch of a sound, independent of its category.
    pub(crate) fn cue(&self, kind: CueKind) -> Toggle {
        toggle(!self.muted_cues.contains(&kind))
    }

    /// Do the switches let the sound through: "Interface sounds", its
    /// category and itself on?
    pub(crate) fn allows(&self, kind: CueKind) -> bool {
        self.enabled == Toggle::On
            && self.category(kind.category()) == Toggle::On
            && self.cue(kind) == Toggle::On
    }

    /// Ticks or unticks "Interface sounds".
    pub(crate) fn flip_enabled(&mut self) {
        self.enabled = toggle(self.enabled == Toggle::Off);
    }

    /// Flips the switch of a category.
    pub(crate) fn flip_category(&mut self, category: CueCategory) {
        if !self.muted_categories.remove(&category) {
            self.muted_categories.insert(category);
        }
    }

    /// Flips the switch of a sound.
    pub(crate) fn flip_cue(&mut self, kind: CueKind) {
        if !self.muted_cues.remove(&kind) {
            self.muted_cues.insert(kind);
        }
    }
}

fn toggle(on: bool) -> Toggle {
    if on { Toggle::On } else { Toggle::Off }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F358: a category switched off mutes all its sounds; switched back
    /// on, each sound finds its own setting, the one switched off
    /// meanwhile included. The other categories are untouched.
    #[test]
    fn a_category_switched_back_on_restores_each_cue() {
        let mut switches = CueSwitches::default();
        assert!(CueKind::ALL.iter().all(|kind| switches.allows(*kind)));
        switches.flip_cue(CueKind::Left);
        switches.flip_category(CueCategory::VoiceMoves);
        switches.flip_cue(CueKind::MovedIn);
        for kind in CueCategory::VoiceMoves.cues() {
            assert!(!switches.allows(kind), "{kind:?}");
        }
        assert_eq!(switches.cue(CueKind::Joined), Toggle::On);
        assert!(switches.allows(CueKind::Mention));
        switches.flip_category(CueCategory::VoiceMoves);
        assert_eq!(switches.category(CueCategory::VoiceMoves), Toggle::On);
        let allowed: Vec<bool> = CueCategory::VoiceMoves
            .cues()
            .map(|kind| switches.allows(kind))
            .collect();
        // Joined, Left, MovedIn, MovedOut.
        assert_eq!(allowed, [true, false, false, true]);
    }

    /// F357: only what is switched off is listed; read back identical.
    #[test]
    fn switches_round_trip() {
        let mut switches = CueSwitches::default();
        assert_eq!(
            serde_json::to_string(&switches).unwrap(),
            r#"{"enabled":"on","muted_categories":[],"muted_cues":[]}"#
        );
        switches.flip_enabled();
        switches.flip_category(CueCategory::AdminActions);
        switches.flip_cue(CueKind::DirectMessage);
        let text = serde_json::to_string(&switches).unwrap();
        assert_eq!(
            text,
            r#"{"enabled":"off","muted_categories":["admin_actions"],"muted_cues":["direct_message"]}"#
        );
        assert_eq!(
            serde_json::from_str::<CueSwitches>(&text).unwrap(),
            switches
        );
    }
}
