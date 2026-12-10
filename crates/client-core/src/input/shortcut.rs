//! Global microphone and headset shortcuts (F143 to F145): modifiers,
//! shortcut validated at construction, default values for each
//! system, labels, and refusal of a shortcut already taken by another line.
//! Pure rules, no listening or file.

use serde::{Deserialize, Serialize};

use super::{InputBinding, KeyName};
use crate::i18n::{InputLabel, InputText, Lang};

/// Maximum number of modifiers of a shortcut (F143).
const MAX_MODIFIERS: usize = 3;

/// Keyboard modifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModifierKey {
    /// Ctrl.
    Control,
    /// Alt (Option).
    Alt,
    /// Maj.
    Shift,
    /// Cmd (Windows).
    Command,
}

impl ModifierKey {
    /// All the modifiers.
    pub const ALL: [Self; 4] = [Self::Control, Self::Alt, Self::Shift, Self::Command];

    /// Key name used when the modifier serves alone as push-to-talk
    /// key.
    pub(crate) fn key_name(self) -> &'static str {
        match self {
            Self::Control => "ctrl",
            Self::Alt => "alt",
            Self::Shift => "shift",
            Self::Command => "cmd",
        }
    }

    /// Modifier designated by this key name, if it is one.
    fn of_key_name(name: &KeyName) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|modifier| modifier.key_name() == name.as_str())
    }

    fn bit(self) -> u8 {
        match self {
            Self::Control => 1,
            Self::Alt => 2,
            Self::Shift => 4,
            Self::Command => 8,
        }
    }

    /// Label of the modifier in a shortcut, depending on the keyboard: a
    /// symbol on Mac, a translated name on PC.
    fn label(self, style: KeyboardStyle, lang: Lang) -> &'static str {
        match (style, self) {
            (KeyboardStyle::Mac, Self::Control) => "⌃",
            (KeyboardStyle::Mac, Self::Alt) => "⌥",
            (KeyboardStyle::Mac, Self::Shift) => "⇧",
            (KeyboardStyle::Mac, Self::Command) => "⌘",
            (KeyboardStyle::Pc, modifier) => InputLabel::PcModifier(modifier).text(lang),
        }
    }
}

/// Set of held modifiers (Ctrl, Shift, Alt, Cmd), from zero to
/// four.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(from = "Vec<ModifierKey>", into = "Vec<ModifierKey>")]
pub struct Modifiers(u8);

impl Modifiers {
    /// Aucun modificateur.
    pub const NONE: Self = Self(0);

    /// Set of these modifiers (duplicates count once).
    pub fn from_keys(keys: impl IntoIterator<Item = ModifierKey>) -> Self {
        Self(keys.into_iter().fold(0, |bits, key| bits | key.bit()))
    }

    /// Aucun modificateur tenu ?
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Is this modifier held?
    pub fn contains(self, key: ModifierKey) -> bool {
        self.0 & key.bit() != 0
    }

    /// Held modifiers, in the order of [`ModifierKey::ALL`].
    pub fn keys(self) -> impl Iterator<Item = ModifierKey> {
        ModifierKey::ALL
            .into_iter()
            .filter(move |key| self.contains(*key))
    }

    fn count(self) -> usize {
        self.keys().count()
    }
}

impl From<Vec<ModifierKey>> for Modifiers {
    fn from(keys: Vec<ModifierKey>) -> Self {
        Self::from_keys(keys)
    }
}

impl From<Modifiers> for Vec<ModifierKey> {
    fn from(modifiers: Modifiers) -> Self {
        modifiers.keys().collect()
    }
}

/// Layout of the modifiers: a Mac's (⌘⇧M) or a PC's
/// (Ctrl+Shift+M).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardStyle {
    /// macOS.
    Mac,
    /// Windows (and any other system).
    Pc,
}

impl KeyboardStyle {
    /// Layout of the system the client runs on.
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Pc
        }
    }
}

/// Shortcut refused at construction (F143).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ShortcutError {
    /// The key is a modifier: a lone modifier is not a
    /// shortcut.
    #[error("a lone modifier is not a shortcut")]
    ModifierAlone,
    /// More than three modifiers.
    #[error("three modifiers at most")]
    TooManyModifiers,
}

/// Microphone or headset shortcut (F143): a key or a mouse
/// button (never the left click: [`super::MouseButton`] does not have it),
/// with 0 to 3 modifiers. The key is never a modifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "ShortcutParts", into = "ShortcutParts")]
pub struct Shortcut {
    key: InputBinding,
    modifiers: Modifiers,
}

/// Saved form of a shortcut, validated on read.
#[derive(Serialize, Deserialize)]
struct ShortcutParts {
    key: InputBinding,
    #[serde(default)]
    modifiers: Modifiers,
}

impl TryFrom<ShortcutParts> for Shortcut {
    type Error = ShortcutError;

    fn try_from(parts: ShortcutParts) -> Result<Self, ShortcutError> {
        Self::new(parts.key, parts.modifiers)
    }
}

impl From<Shortcut> for ShortcutParts {
    fn from(shortcut: Shortcut) -> Self {
        Self {
            key: shortcut.key,
            modifiers: shortcut.modifiers,
        }
    }
}

impl Shortcut {
    /// Valide un raccourci.
    pub fn new(key: InputBinding, modifiers: Modifiers) -> Result<Self, ShortcutError> {
        if let InputBinding::Key(name) = &key
            && ModifierKey::of_key_name(name).is_some()
        {
            return Err(ShortcutError::ModifierAlone);
        }
        if modifiers.count() > MAX_MODIFIERS {
            return Err(ShortcutError::TooManyModifiers);
        }
        Ok(Self { key, modifiers })
    }

    /// Key or button.
    pub fn key(&self) -> &InputBinding {
        &self.key
    }

    /// Modifiers to hold.
    pub fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    /// Label in French (debug export, F189); the interface uses
    /// [`Self::text`].
    pub fn label(&self, style: KeyboardStyle) -> String {
        self.text(style, Lang::Fr)
    }

    /// Label: "Ctrl+Maj+M" on PC, "⌘⇧M" on Mac (F144), in the
    /// interface language.
    pub fn text(&self, style: KeyboardStyle, lang: Lang) -> String {
        // Displayed order: Ctrl, Alt, Cmd, Shift on Mac ("⌘⇧M"); Ctrl,
        // Alt, Shift, Win on PC ("Ctrl+Maj+M").
        let order = match style {
            KeyboardStyle::Mac => [
                ModifierKey::Control,
                ModifierKey::Alt,
                ModifierKey::Command,
                ModifierKey::Shift,
            ],
            KeyboardStyle::Pc => [
                ModifierKey::Control,
                ModifierKey::Alt,
                ModifierKey::Shift,
                ModifierKey::Command,
            ],
        };
        let mut parts: Vec<&str> = order
            .into_iter()
            .filter(|key| self.modifiers.contains(*key))
            .map(|key| key.label(style, lang))
            .collect();
        let key = self.key.text(lang);
        parts.push(&key);
        let separator = match style {
            KeyboardStyle::Mac => "",
            KeyboardStyle::Pc => "+",
        };
        parts.join(separator)
    }

    /// Default shortcut of a character key with Cmd+Shift (Mac) or
    /// Ctrl+Shift (PC).
    fn default_for(letter: &str, style: KeyboardStyle) -> Option<Self> {
        let main = match style {
            KeyboardStyle::Mac => ModifierKey::Command,
            KeyboardStyle::Pc => ModifierKey::Control,
        };
        let key = InputBinding::Key(KeyName::new(letter).ok()?);
        Self::new(key, Modifiers::from_keys([main, ModifierKey::Shift])).ok()
    }
}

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
    /// Microphone or headset shortcut (F143).
    Toggle(ShortcutAction),
}

impl ShortcutLine {
    /// The three rows, in the order of the tab.
    pub const ALL: [Self; 3] = [
        Self::PushToTalk,
        Self::Toggle(ShortcutAction::ToggleMic),
        Self::Toggle(ShortcutAction::ToggleDeafen),
    ];

    /// Name of the row in the interface language.
    pub fn text(self, lang: Lang) -> &'static str {
        InputLabel::Line(self).text(lang)
    }
}

/// Microphone and headset shortcuts chosen, kept from one launch to
/// the next (F144); `None`: shortcut cleared. A file without shortcuts
/// takes the system's default values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcuts {
    /// Mute or unmute the microphone.
    pub mic: Option<Shortcut>,
    /// Mute or unmute the sound.
    pub deafen: Option<Shortcut>,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self::defaults(KeyboardStyle::current())
    }
}

impl Shortcuts {
    /// Default values (F144): "⌘⇧M" and "⌘⇧D" on Mac,
    /// "Ctrl+Maj+M" and "Ctrl+Maj+D" on PC.
    pub fn defaults(style: KeyboardStyle) -> Self {
        Self {
            mic: Shortcut::default_for("m", style),
            deafen: Shortcut::default_for("d", style),
        }
    }

    /// Shortcut of an action.
    pub fn get(&self, action: ShortcutAction) -> Option<&Shortcut> {
        match action {
            ShortcutAction::ToggleMic => self.mic.as_ref(),
            ShortcutAction::ToggleDeafen => self.deafen.as_ref(),
        }
    }

    /// Chooses (or clears) the shortcut of an action.
    pub fn set(&mut self, action: ShortcutAction, shortcut: Option<Shortcut>) {
        match action {
            ShortcutAction::ToggleMic => self.mic = shortcut,
            ShortcutAction::ToggleDeafen => self.deafen = shortcut,
        }
    }
}

/// Line that already has this shortcut, other than `line` (F145). The listener opens
/// push-to-talk whatever the modifiers held: its key
/// is therefore taken for any shortcut on the same key, with or without
/// modifiers, in both directions. A push-to-talk on a modifier
/// ("Ctrl") does not take the shortcuts that require it: those then
/// also open push-to-talk for the duration of the press (deliberate choice).
#[cfg_attr(not(feature = "share"), allow(dead_code))]
pub(crate) fn taken_by(
    line: ShortcutLine,
    key: &InputBinding,
    modifiers: Modifiers,
    push_to_talk: Option<&InputBinding>,
    shortcuts: &Shortcuts,
) -> Option<ShortcutLine> {
    ShortcutLine::ALL.into_iter().find(|other| {
        *other != line
            && match (line, other) {
                (_, ShortcutLine::PushToTalk) => push_to_talk == Some(key),
                (ShortcutLine::PushToTalk, ShortcutLine::Toggle(action)) => shortcuts
                    .get(*action)
                    .is_some_and(|taken| taken.key() == key),
                (ShortcutLine::Toggle(_), ShortcutLine::Toggle(action)) => shortcuts
                    .get(*action)
                    .is_some_and(|taken| taken.key() == key && taken.modifiers() == modifiers),
            }
    })
}

/// Refusal of an already-taken shortcut (F145), in the interface language.
#[cfg_attr(not(feature = "share"), allow(dead_code))]
pub(crate) fn taken_text(line: ShortcutLine, lang: Lang) -> String {
    InputText::TakenBy(line).text(lang)
}

/// The same refusal, in French, as the module's tests check it.
#[cfg(test)]
fn taken_message(line: ShortcutLine) -> String {
    taken_text(line, Lang::Fr)
}

#[cfg(test)]
mod tests;
