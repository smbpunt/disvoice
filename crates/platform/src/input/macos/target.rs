//! Décision pure de l'écoute macOS : ce qu'elle guette et l'effet de
//! chaque événement reçu, testables sans autorisation du système.

use disvoice_client_core::{InputBinding, InputError, InputEvent, MouseButton};
use objc2_core_graphics::{CGEventFlags, CGEventMask, CGEventType};

use super::super::keymap::{self, Modifier, Target};

/// Numéro du bouton droit pour macOS (événements `RightMouse*`).
pub(super) const RIGHT_BUTTON: i64 = 1;

/// Ce que l'écoute guette, en termes de macOS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MacTarget {
    /// Codes de touche de place fixe.
    Codes(&'static [u16]),
    /// Touche qui produit ce caractère : son code est appris au premier
    /// appui qui le produit.
    Char(char),
    /// Modificateur seul.
    Flag(CGEventFlags),
    /// Bouton de souris (numéro de macOS : 1 droit, 2 milieu, 3 et 4
    /// latéraux).
    Mouse(i64),
}

impl MacTarget {
    pub(super) fn of(binding: &InputBinding) -> Result<Self, InputError> {
        Ok(
            match keymap::target(binding).ok_or(InputError::InvalidKey)? {
                Target::Named(key) => match key.mac_codes() {
                    [] => return Err(InputError::InvalidKey),
                    codes => Self::Codes(codes),
                },
                Target::Char(single) => Self::Char(single),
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
    pub(super) fn mask(self) -> CGEventMask {
        let kinds: &[CGEventType] = match self {
            Self::Codes(_) | Self::Char(_) => &[CGEventType::KeyDown, CGEventType::KeyUp],
            Self::Flag(_) => &[CGEventType::FlagsChanged],
            Self::Mouse(RIGHT_BUTTON) => &[CGEventType::RightMouseDown, CGEventType::RightMouseUp],
            Self::Mouse(_) => &[CGEventType::OtherMouseDown, CGEventType::OtherMouseUp],
        };
        kinds.iter().fold(0, |mask, kind| mask | (1 << kind.0))
    }

    /// Ce qu'il faut relire de l'état réel pour savoir si la touche est
    /// encore tenue ; `learned` est le code appris d'une touche caractère.
    pub(super) fn probe(self, learned: Option<u16>) -> Probe {
        match (self, learned) {
            (Self::Codes(codes), _) => Probe::Keys(codes),
            (Self::Char(_), Some(code)) => Probe::Key(code),
            (Self::Char(_), None) => Probe::Nothing,
            (Self::Flag(flag), _) => Probe::Flag(flag),
            (Self::Mouse(button), _) => Probe::Button(button),
        }
    }

    /// Le clavier demande l'autorisation « Surveillance des saisies ».
    pub(super) fn needs_permission(self) -> bool {
        !matches!(self, Self::Mouse(_))
    }
}

/// État réel à relire pour le garde-fou du relâchement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Probe {
    /// Une de ces touches.
    Keys(&'static [u16]),
    /// La touche caractère, par son code appris.
    Key(u16),
    /// Ce modificateur.
    Flag(CGEventFlags),
    /// Ce bouton de souris.
    Button(i64),
    /// Rien à relire : la touche n'a jamais été vue enfoncée.
    Nothing,
}

/// Événement reçu, réduit à ce qui compte pour la décision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Seen {
    Key {
        code: u16,
        down: bool,
        /// Caractère produit (en minuscule), lu seulement s'il sert.
        text: Option<char>,
    },
    Flags(CGEventFlags),
    Mouse {
        button: i64,
        down: bool,
    },
    /// Le système a désactivé l'écoute (délai dépassé, saisie sécurisée).
    Lost,
}

/// Effet d'un événement sur la touche suivie, et code appris en passant.
pub(super) fn decide(
    target: MacTarget,
    seen: Seen,
    learned: Option<u16>,
) -> (Option<InputEvent>, Option<u16>) {
    let event = |down| {
        if down {
            InputEvent::Pressed
        } else {
            InputEvent::Released
        }
    };
    match (target, seen) {
        (_, Seen::Lost) => (Some(InputEvent::Released), learned),
        (MacTarget::Codes(codes), Seen::Key { code, down, .. }) if codes.contains(&code) => {
            (Some(event(down)), learned)
        }
        (MacTarget::Char(_), Seen::Key { code, down, .. }) if learned == Some(code) => {
            (Some(event(down)), learned)
        }
        (
            MacTarget::Char(wanted),
            Seen::Key {
                code,
                down: true,
                text: Some(text),
            },
        ) if text == wanted => (Some(InputEvent::Pressed), Some(code)),
        (MacTarget::Flag(flag), Seen::Flags(flags)) => (Some(event(flags.contains(flag))), learned),
        (MacTarget::Mouse(wanted), Seen::Mouse { button, down }) if button == wanted => {
            (Some(event(down)), learned)
        }
        _ => (None, learned),
    }
}
