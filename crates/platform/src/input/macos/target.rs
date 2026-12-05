//! Décision pure de l'écoute macOS : ce qu'elle guette et l'effet de
//! chaque événement reçu, testables sans autorisation du système.

use disvoice_client_core::{
    InputBinding, InputError, InputEvent, ModifierKey, Modifiers, MouseButton,
};
use objc2_core_graphics::{CGEventFlags, CGEventMask, CGEventType};

use super::super::keymap::{self, Modifier, Target};
use super::super::layer::{KeyChars, Layer, find_char};

/// Numéro du bouton droit pour macOS (événements `RightMouse*`).
pub(super) const RIGHT_BUTTON: i64 = 1;

/// Ce que l'écoute guette, en termes de macOS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum MacTarget {
    /// Codes de touche, avec la couche de la disposition qui porte le
    /// caractère choisi (touche nommée : toujours sans modificateur).
    Keys(Vec<(u16, Layer)>),
    /// Modificateur seul.
    Flag(CGEventFlags),
    /// Bouton de souris (numéro de macOS : 1 droit, 2 milieu, 3 et 4
    /// latéraux).
    Mouse(i64),
}

impl MacTarget {
    /// Cible de la touche choisie ; une touche caractère est cherchée
    /// sur `layout`, la disposition active.
    pub(super) fn of(binding: &InputBinding, layout: &[KeyChars]) -> Result<Self, InputError> {
        Ok(
            match keymap::target(binding).ok_or(InputError::InvalidKey)? {
                Target::Named(key) => match key.mac_codes() {
                    [] => return Err(InputError::InvalidKey),
                    codes => Self::Keys(codes.iter().map(|&code| (code, Layer::Base)).collect()),
                },
                Target::Char(single) => match find_char(layout, single) {
                    found if found.is_empty() => return Err(InputError::InvalidKey),
                    found => Self::Keys(found),
                },
                Target::Modifier(modifier) => Self::Flag(match modifier {
                    Modifier::Control => CGEventFlags::MaskControl,
                    Modifier::Alt => CGEventFlags::MaskAlternate,
                    Modifier::Shift => CGEventFlags::MaskShift,
                    Modifier::Command => CGEventFlags::MaskCommand,
                }),
                Target::Mouse(button) => Self::Mouse(match button {
                    MouseButton::Right => RIGHT_BUTTON,
                    MouseButton::Middle => 2,
                    MouseButton::Back => 3,
                    MouseButton::Forward => 4,
                }),
            },
        )
    }

    /// Événements à recevoir.
    pub(super) fn mask(&self) -> CGEventMask {
        let kinds: &[CGEventType] = match self {
            Self::Keys(_) => &[CGEventType::KeyDown, CGEventType::KeyUp],
            Self::Flag(_) => &[CGEventType::FlagsChanged],
            Self::Mouse(RIGHT_BUTTON) => &[CGEventType::RightMouseDown, CGEventType::RightMouseUp],
            Self::Mouse(_) => &[CGEventType::OtherMouseDown, CGEventType::OtherMouseUp],
        };
        kinds.iter().fold(0, |mask, kind| mask | (1 << kind.0))
    }

    /// Ce qu'il faut relire de l'état réel pour savoir si la touche est
    /// encore tenue.
    pub(super) fn probe(&self) -> Probe {
        match self {
            Self::Keys(keys) => Probe::Keys(keys.iter().map(|&(code, _)| code).collect()),
            Self::Flag(flag) => Probe::Flag(*flag),
            Self::Mouse(button) => Probe::Button(*button),
        }
    }

    /// Le clavier demande l'autorisation « Surveillance des saisies ».
    pub(super) fn needs_permission(&self) -> bool {
        !matches!(self, Self::Mouse(_))
    }
}

/// État réel à relire pour le garde-fou du relâchement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Probe {
    /// Une de ces touches.
    Keys(Vec<u16>),
    /// Ce modificateur.
    Flag(CGEventFlags),
    /// Ce bouton de souris.
    Button(i64),
}

/// Événement reçu, réduit à ce qui compte pour la décision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Seen {
    Key {
        code: u16,
        down: bool,
        /// Modificateurs tenus.
        held: Modifiers,
    },
    Flags(CGEventFlags),
    Mouse {
        button: i64,
        down: bool,
        /// Modificateurs tenus.
        held: Modifiers,
    },
    /// Le système a désactivé l'écoute (délai dépassé, saisie sécurisée).
    Lost,
}

/// Effet d'un événement sur la touche suivie, et la couche de la touche
/// (ce qui fixe les modificateurs exigés d'un raccourci).
pub(super) fn decide(target: &MacTarget, seen: Seen) -> Option<(InputEvent, Layer)> {
    let event = |down| {
        if down {
            InputEvent::Pressed
        } else {
            InputEvent::Released
        }
    };
    match (target, seen) {
        (_, Seen::Lost) => Some((InputEvent::Released, Layer::Base)),
        (MacTarget::Keys(keys), Seen::Key { code, down, .. }) => keys
            .iter()
            .find(|(wanted, _)| *wanted == code)
            .map(|&(_, layer)| (event(down), layer)),
        (MacTarget::Flag(flag), Seen::Flags(flags)) => {
            Some((event(flags.contains(*flag)), Layer::Base))
        }
        (MacTarget::Mouse(wanted), Seen::Mouse { button, down, .. }) if button == *wanted => {
            Some((event(down), Layer::Base))
        }
        _ => None,
    }
}

/// Modificateurs tenus d'après les drapeaux d'un événement (Ctrl, Option,
/// Maj, Cmd ; les autres drapeaux, verrouillage des majuscules ou « fn »,
/// ne comptent pas).
pub(super) fn modifiers_of(flags: CGEventFlags) -> Modifiers {
    Modifiers::from_keys(
        [
            (CGEventFlags::MaskControl, ModifierKey::Control),
            (CGEventFlags::MaskAlternate, ModifierKey::Alt),
            (CGEventFlags::MaskShift, ModifierKey::Shift),
            (CGEventFlags::MaskCommand, ModifierKey::Command),
        ]
        .into_iter()
        .filter(|(flag, _)| flags.contains(*flag))
        .map(|(_, key)| key),
    )
}

/// Modificateurs tenus lors de l'événement, s'il en porte.
pub(super) fn held(seen: Seen) -> Modifiers {
    match seen {
        Seen::Key { held, .. } | Seen::Mouse { held, .. } => held,
        Seen::Flags(flags) => modifiers_of(flags),
        Seen::Lost => Modifiers::NONE,
    }
}
