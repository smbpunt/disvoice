//! Raccourcis globaux du micro et du casque (F143 à F145) : modificateurs,
//! raccourci validé à la construction, valeurs par défaut de chaque
//! système, libellés, et refus d'un raccourci déjà pris par une autre ligne.
//! Règles pures, sans écoute ni fichier.

use serde::{Deserialize, Serialize};

use super::{InputBinding, KeyName};

/// Nombre maximal de modificateurs d'un raccourci (F143).
const MAX_MODIFIERS: usize = 3;

/// Modificateur du clavier.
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
    /// Tous les modificateurs.
    pub const ALL: [Self; 4] = [Self::Control, Self::Alt, Self::Shift, Self::Command];

    /// Nom de touche retenu quand le modificateur sert seul de touche de
    /// push-to-talk.
    pub(crate) fn key_name(self) -> &'static str {
        match self {
            Self::Control => "ctrl",
            Self::Alt => "alt",
            Self::Shift => "shift",
            Self::Command => "cmd",
        }
    }

    /// Modificateur que désigne ce nom de touche, s'il en est un.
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

    /// Libellé du modificateur dans un raccourci, selon le clavier.
    fn label(self, style: KeyboardStyle) -> &'static str {
        match (style, self) {
            (KeyboardStyle::Mac, Self::Control) => "⌃",
            (KeyboardStyle::Mac, Self::Alt) => "⌥",
            (KeyboardStyle::Mac, Self::Shift) => "⇧",
            (KeyboardStyle::Mac, Self::Command) => "⌘",
            (KeyboardStyle::Pc, Self::Control) => "Ctrl",
            (KeyboardStyle::Pc, Self::Alt) => "Alt",
            (KeyboardStyle::Pc, Self::Shift) => "Maj",
            (KeyboardStyle::Pc, Self::Command) => "Win",
        }
    }
}

/// Ensemble des modificateurs tenus (Ctrl, Maj, Alt, Cmd), de zéro à
/// quatre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(from = "Vec<ModifierKey>", into = "Vec<ModifierKey>")]
pub struct Modifiers(u8);

impl Modifiers {
    /// Aucun modificateur.
    pub const NONE: Self = Self(0);

    /// Ensemble de ces modificateurs (les doublons comptent une fois).
    pub fn from_keys(keys: impl IntoIterator<Item = ModifierKey>) -> Self {
        Self(keys.into_iter().fold(0, |bits, key| bits | key.bit()))
    }

    /// Aucun modificateur tenu ?
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Ce modificateur est-il tenu ?
    pub fn contains(self, key: ModifierKey) -> bool {
        self.0 & key.bit() != 0
    }

    /// Modificateurs tenus, dans l'ordre de [`ModifierKey::ALL`].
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

/// Disposition des modificateurs : celle d'un Mac (⌘⇧M) ou d'un PC
/// (Ctrl+Maj+M).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardStyle {
    /// macOS.
    Mac,
    /// Windows (et tout autre système).
    Pc,
}

impl KeyboardStyle {
    /// Disposition du système où tourne le client.
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Pc
        }
    }
}

/// Raccourci refusé à la construction (F143).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ShortcutError {
    /// La touche est un modificateur : un modificateur seul n'est pas un
    /// raccourci.
    #[error("un modificateur seul n'est pas un raccourci")]
    ModifierAlone,
    /// Plus de trois modificateurs.
    #[error("trois modificateurs au plus")]
    TooManyModifiers,
}

/// Raccourci du micro ou du casque (F143) : une touche ou un bouton de
/// souris (jamais le clic gauche : [`super::MouseButton`] ne l'a pas),
/// avec 0 à 3 modificateurs. La touche n'est jamais un modificateur.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "ShortcutParts", into = "ShortcutParts")]
pub struct Shortcut {
    key: InputBinding,
    modifiers: Modifiers,
}

/// Forme enregistrée d'un raccourci, validée à la relecture.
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

    /// Touche ou bouton.
    pub fn key(&self) -> &InputBinding {
        &self.key
    }

    /// Modificateurs à tenir.
    pub fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    /// Libellé : « Ctrl+Maj+M » sur PC, « ⌘⇧M » sur Mac (F144).
    pub fn label(&self, style: KeyboardStyle) -> String {
        // Ordre affiché : Ctrl, Alt, Cmd, Maj sur Mac (« ⌘⇧M ») ; Ctrl,
        // Alt, Maj, Win sur PC (« Ctrl+Maj+M »).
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
            .map(|key| key.label(style))
            .collect();
        let key = self.key.label();
        parts.push(&key);
        let separator = match style {
            KeyboardStyle::Mac => "",
            KeyboardStyle::Pc => "+",
        };
        parts.join(separator)
    }

    /// Raccourci par défaut d'une touche caractère avec Cmd+Maj (Mac) ou
    /// Ctrl+Maj (PC).
    fn default_for(letter: &str, style: KeyboardStyle) -> Option<Self> {
        let main = match style {
            KeyboardStyle::Mac => ModifierKey::Command,
            KeyboardStyle::Pc => ModifierKey::Control,
        };
        let key = InputBinding::Key(KeyName::new(letter).ok()?);
        Self::new(key, Modifiers::from_keys([main, ModifierKey::Shift])).ok()
    }
}

/// Ce que fait un raccourci : exactement ce que fait le bouton (F145).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutAction {
    /// Couper ou rétablir le micro.
    ToggleMic,
    /// Couper ou rétablir le son (casque).
    ToggleDeafen,
}

impl ShortcutAction {
    /// Les deux actions, dans l'ordre de l'onglet.
    pub const ALL: [Self; 2] = [Self::ToggleMic, Self::ToggleDeafen];
}

/// Ligne de l'onglet « Raccourcis » (F142).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutLine {
    /// Touche de push-to-talk (F100 : une touche, sans combinaison).
    PushToTalk,
    /// Raccourci du micro ou du casque (F143).
    Toggle(ShortcutAction),
}

impl ShortcutLine {
    /// Les trois lignes, dans l'ordre de l'onglet.
    pub const ALL: [Self; 3] = [
        Self::PushToTalk,
        Self::Toggle(ShortcutAction::ToggleMic),
        Self::Toggle(ShortcutAction::ToggleDeafen),
    ];

    /// Nom de la ligne.
    pub fn label(self) -> &'static str {
        match self {
            Self::PushToTalk => "Push-to-talk",
            Self::Toggle(ShortcutAction::ToggleMic) => "Couper ou rétablir le micro",
            Self::Toggle(ShortcutAction::ToggleDeafen) => "Couper ou rétablir le son",
        }
    }
}

/// Raccourcis du micro et du casque choisis, gardés d'un lancement à
/// l'autre (F144) ; `None` : raccourci effacé. Un fichier sans raccourci
/// prend les valeurs par défaut du système.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcuts {
    /// Couper ou rétablir le micro.
    pub mic: Option<Shortcut>,
    /// Couper ou rétablir le son.
    pub deafen: Option<Shortcut>,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self::defaults(KeyboardStyle::current())
    }
}

impl Shortcuts {
    /// Valeurs par défaut (F144) : « ⌘⇧M » et « ⌘⇧D » sur Mac,
    /// « Ctrl+Maj+M » et « Ctrl+Maj+D » sur PC.
    pub fn defaults(style: KeyboardStyle) -> Self {
        Self {
            mic: Shortcut::default_for("m", style),
            deafen: Shortcut::default_for("d", style),
        }
    }

    /// Raccourci d'une action.
    pub fn get(&self, action: ShortcutAction) -> Option<&Shortcut> {
        match action {
            ShortcutAction::ToggleMic => self.mic.as_ref(),
            ShortcutAction::ToggleDeafen => self.deafen.as_ref(),
        }
    }

    /// Choisit (ou efface) le raccourci d'une action.
    pub fn set(&mut self, action: ShortcutAction, shortcut: Option<Shortcut>) {
        match action {
            ShortcutAction::ToggleMic => self.mic = shortcut,
            ShortcutAction::ToggleDeafen => self.deafen = shortcut,
        }
    }
}

/// Ligne qui a déjà ce raccourci, autre que `line` (F145). L'écoute ouvre
/// le push-to-talk quels que soient les modificateurs tenus : sa touche
/// est donc prise pour tout raccourci sur la même touche, avec ou sans
/// modificateurs, et un push-to-talk sur un modificateur (« Maj ») prend
/// tout raccourci qui exige ce modificateur.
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
                (_, ShortcutLine::PushToTalk) => {
                    push_to_talk.is_some_and(|ptt| opens_push_to_talk(ptt, key, modifiers))
                }
                (ShortcutLine::PushToTalk, ShortcutLine::Toggle(action)) => shortcuts
                    .get(*action)
                    .is_some_and(|taken| opens_push_to_talk(key, taken.key(), taken.modifiers())),
                (ShortcutLine::Toggle(_), ShortcutLine::Toggle(action)) => shortcuts
                    .get(*action)
                    .is_some_and(|taken| taken.key() == key && taken.modifiers() == modifiers),
            }
    })
}

/// Appuyer le raccourci (`key` avec `modifiers`) ouvre-t-il aussi le
/// push-to-talk posé sur `push_to_talk` ?
fn opens_push_to_talk(
    push_to_talk: &InputBinding,
    key: &InputBinding,
    modifiers: Modifiers,
) -> bool {
    push_to_talk == key
        || matches!(push_to_talk, InputBinding::Key(name)
            if ModifierKey::of_key_name(name).is_some_and(|modifier| modifiers.contains(modifier)))
}

/// Refus d'un raccourci déjà pris (F145).
#[cfg_attr(not(feature = "share"), allow(dead_code))]
pub(crate) fn taken_message(line: ShortcutLine) -> String {
    format!("Déjà utilisé par « {} »", line.label())
}

#[cfg(test)]
mod tests;
