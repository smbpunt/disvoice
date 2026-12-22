//! Rows of the "Shortcuts" tab (F142, F432) and refusal of a key or a
//! shortcut already taken by another row (F145).

#[cfg(feature = "share")]
use super::{InputBinding, Modifiers, Shortcuts};
#[cfg(feature = "share")]
use crate::i18n::InputText;
use crate::i18n::{InputLabel, Lang};

/// What a shortcut does: exactly what the button does (F145).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutAction {
    /// Mute or unmute the microphone.
    ToggleMic,
    /// Mute or unmute the sound (headset).
    ToggleDeafen,
}

impl ShortcutAction {
    /// The two actions, in the order of the tab.
    pub const ALL: [Self; 2] = [Self::ToggleMic, Self::ToggleDeafen];
}

/// Row of the "Shortcuts" tab (F142).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutLine {
    /// Push-to-talk key (F100: a key, no combination).
    PushToTalk,
    /// Priority speaker key (F432: a key, no combination).
    PrioritySpeaker,
    /// Microphone or headset shortcut (F143).
    Toggle(ShortcutAction),
}

impl ShortcutLine {
    /// The four rows, in the order of the tab.
    pub const ALL: [Self; 4] = [
        Self::PushToTalk,
        Self::PrioritySpeaker,
        Self::Toggle(ShortcutAction::ToggleMic),
        Self::Toggle(ShortcutAction::ToggleDeafen),
    ];

    /// Name of the row in the interface language.
    pub fn text(self, lang: Lang) -> &'static str {
        InputLabel::Line(self).text(lang)
    }
}

/// Key held to speak: a key alone, followed as pressed or released.
#[cfg(feature = "share")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeldKey {
    /// Push-to-talk (F100).
    PushToTalk,
    /// Priority speaker (F432).
    PrioritySpeaker,
}

#[cfg(feature = "share")]
impl HeldKey {
    /// Its row.
    pub(crate) fn line(self) -> ShortcutLine {
        match self {
            Self::PushToTalk => ShortcutLine::PushToTalk,
            Self::PrioritySpeaker => ShortcutLine::PrioritySpeaker,
        }
    }
}

/// Everything chosen in the tab.
#[cfg(feature = "share")]
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChosenKeys<'a> {
    pub(crate) push_to_talk: Option<&'a InputBinding>,
    pub(crate) priority_speaker: Option<&'a InputBinding>,
    pub(crate) shortcuts: &'a Shortcuts,
}

/// Line that already has this shortcut, other than `line` (F145). The listener
/// follows a held key whatever the modifiers held: its key is therefore taken
/// for any other row on the same key, with or without modifiers, in both
/// directions. A held key on a modifier ("Ctrl") does not take the shortcuts
/// that require it: those then also open the microphone for the duration of
/// the press (deliberate choice).
#[cfg(feature = "share")]
pub(crate) fn taken_by(
    line: ShortcutLine,
    key: &InputBinding,
    modifiers: Modifiers,
    chosen: ChosenKeys<'_>,
) -> Option<ShortcutLine> {
    ShortcutLine::ALL.into_iter().find(|other| {
        *other != line
            && match (line, other) {
                (_, ShortcutLine::PushToTalk) => chosen.push_to_talk == Some(key),
                (_, ShortcutLine::PrioritySpeaker) => chosen.priority_speaker == Some(key),
                (
                    ShortcutLine::PushToTalk | ShortcutLine::PrioritySpeaker,
                    ShortcutLine::Toggle(action),
                ) => chosen
                    .shortcuts
                    .get(*action)
                    .is_some_and(|taken| taken.key() == key),
                (ShortcutLine::Toggle(_), ShortcutLine::Toggle(action)) => chosen
                    .shortcuts
                    .get(*action)
                    .is_some_and(|taken| taken.key() == key && taken.modifiers() == modifiers),
            }
    })
}

/// Refusal of an already-taken shortcut (F145), in the interface language.
#[cfg(feature = "share")]
pub(crate) fn taken_text(line: ShortcutLine, lang: Lang) -> String {
    InputText::TakenBy(line).text(lang)
}

#[cfg(all(test, feature = "share"))]
mod tests;
