//! Page de réglages à onglets (F61) : audio et micro (F62), identité
//! (F63), journaux (F64). Chaque onglet ne laisse passer que ses actions.

use super::super::field_text::Revisions;
use super::super::intent::{
    Field, Intent, LogLevelFilter, ModifierKey, SettingsTab, ShortcutAction, ShortcutLine, Slider,
};
use super::super::log_view::LogBuffer;
use super::identity::IdentityPanel;
use crate::audio::DeviceInfo;

/// Liste de périphériques proposée (F22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DeviceList {
    /// Énumération en cours.
    Loading,
    /// Périphériques d'entrée et de sortie disponibles.
    Ready {
        inputs: Vec<DeviceInfo>,
        outputs: Vec<DeviceInfo>,
    },
    /// Énumération impossible.
    Failed(String),
}

/// Onglet « Journaux » : dernières lignes lues et filtre (F64).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LogPanel {
    pub(crate) buffer: LogBuffer,
    pub(crate) filter: LogLevelFilter,
    /// Dernière lecture du fichier impossible.
    pub(crate) error: Option<String>,
}

impl LogPanel {
    /// Résultat d'une lecture de la fin du fichier.
    pub(crate) fn read(&mut self, lines: Result<Vec<String>, String>) {
        match lines {
            Ok(lines) => {
                self.error = None;
                for line in lines {
                    self.buffer.push(line);
                }
            }
            Err(error) => self.error = Some(error),
        }
    }
}

/// Saisie de la touche de push-to-talk (F100) ou d'un raccourci (F143).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum KeyCapture {
    /// Pas de saisie.
    #[default]
    Idle,
    /// Push-to-talk : en attente d'une touche ou d'un bouton de souris,
    /// avec les modificateurs tenus jusqu'ici.
    PushToTalk(Chord),
    /// Raccourci du micro ou du casque : en attente d'une touche ou d'un
    /// bouton de souris, avec les modificateurs tenus lors de l'appui.
    Shortcut(ShortcutAction),
}

impl KeyCapture {
    /// Ligne en cours de saisie.
    pub(crate) fn line(self) -> Option<ShortcutLine> {
        match self {
            Self::Idle => None,
            Self::PushToTalk(_) => Some(ShortcutLine::PushToTalk),
            Self::Shortcut(action) => Some(ShortcutLine::Toggle(action)),
        }
    }
}

/// Modificateurs tenus pendant la saisie. Un modificateur seul n'est retenu
/// qu'à son relâchement, si rien d'autre n'a été enfoncé entre-temps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Chord {
    /// Aucun modificateur tenu.
    Free,
    /// Un seul modificateur, encore tenu.
    Single(ModifierKey),
    /// Une autre touche ou un autre modificateur s'y est ajouté.
    Combination,
}

/// Suite d'un changement des modificateurs tenus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChordStep {
    /// La saisie continue.
    Pending(Chord),
    /// Modificateur relâché seul : c'est la touche choisie.
    Chosen(ModifierKey),
    /// Combinaison relâchée : refusée.
    Refused,
}

impl Chord {
    /// Modificateurs maintenant tenus : `held`.
    pub(crate) fn next(self, held: &[ModifierKey]) -> ChordStep {
        match (self, held) {
            (Self::Free, []) => ChordStep::Pending(Self::Free),
            (Self::Single(key), []) => ChordStep::Chosen(key),
            (Self::Combination, []) => ChordStep::Refused,
            (Self::Free, [key]) => ChordStep::Pending(Self::Single(*key)),
            (Self::Single(kept), [key]) if kept == *key => ChordStep::Pending(self),
            (Self::Single(_) | Self::Combination, [_]) | (_, [_, _, ..]) => {
                ChordStep::Pending(Self::Combination)
            }
        }
    }
}

/// Onglet « Audio et micro » : saisie de la touche et des raccourcis
/// (l'onglet « Raccourcis » de F142 les reprendra).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AudioPanel {
    pub(crate) capture: KeyCapture,
    /// Dernière touche refusée pendant la saisie (combinaison, nom
    /// invalide, déjà prise par une autre ligne).
    pub(crate) capture_error: Option<String>,
}

/// Onglet affiché et son état.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    Audio(AudioPanel),
    Identity(IdentityPanel),
    Logs(LogPanel),
}

/// Page de réglages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SettingsPanel {
    /// Périphériques, énumérés à l'ouverture de la page.
    pub(crate) devices: DeviceList,
    pub(crate) page: SettingsPage,
}

impl SettingsPanel {
    /// Page ouverte sur l'onglet audio.
    pub(crate) fn new() -> Self {
        Self {
            devices: DeviceList::Loading,
            page: SettingsPage::Audio(AudioPanel::default()),
        }
    }

    /// Onglet affiché.
    pub(crate) fn tab(&self) -> SettingsTab {
        match self.page {
            SettingsPage::Audio(_) => SettingsTab::Audio,
            SettingsPage::Identity(_) => SettingsTab::Identity,
            SettingsPage::Logs(_) => SettingsTab::Logs,
        }
    }

    /// Change d'onglet ; l'onglet quitté repart de zéro au retour.
    pub(crate) fn show(&mut self, tab: SettingsTab, revisions: &mut Revisions) {
        if tab == self.tab() {
            return;
        }
        self.page = match tab {
            SettingsTab::Audio => SettingsPage::Audio(AudioPanel::default()),
            SettingsTab::Identity => SettingsPage::Identity(IdentityPanel::new(revisions)),
            SettingsTab::Logs => SettingsPage::Logs(LogPanel::default()),
        };
    }

    /// Ligne en cours de saisie dans l'onglet audio, s'il y en a une.
    pub(crate) fn capture_line(&self) -> Option<ShortcutLine> {
        match &self.page {
            SettingsPage::Audio(audio) => audio.capture.line(),
            SettingsPage::Identity(_) | SettingsPage::Logs(_) => None,
        }
    }

    /// Onglet « Audio et micro », s'il est affiché.
    pub(crate) fn audio_mut(&mut self) -> Option<&mut AudioPanel> {
        match &mut self.page {
            SettingsPage::Audio(audio) => Some(audio),
            SettingsPage::Identity(_) | SettingsPage::Logs(_) => None,
        }
    }

    /// Onglet « Identité », s'il est affiché.
    pub(crate) fn identity_mut(&mut self) -> Option<&mut IdentityPanel> {
        match &mut self.page {
            SettingsPage::Identity(identity) => Some(identity),
            SettingsPage::Audio(_) | SettingsPage::Logs(_) => None,
        }
    }

    /// Onglet « Journaux », s'il est affiché.
    pub(crate) fn logs_mut(&mut self) -> Option<&mut LogPanel> {
        match &mut self.page {
            SettingsPage::Logs(logs) => Some(logs),
            SettingsPage::Audio(_) | SettingsPage::Identity(_) => None,
        }
    }

    /// Échap : renonce d'abord à ce que l'onglet a en cours ; `false` s'il
    /// n'y avait rien (la page se ferme alors).
    pub(crate) fn cancel(&mut self) -> bool {
        match &mut self.page {
            SettingsPage::Identity(identity) => identity.cancel(),
            SettingsPage::Audio(audio) => {
                let waiting = audio.capture != KeyCapture::Idle;
                audio.capture = KeyCapture::Idle;
                waiting
            }
            SettingsPage::Logs(_) => false,
        }
    }

    /// L'action est-elle possible sur l'onglet affiché ? Le changement
    /// d'onglet l'est toujours.
    pub(crate) fn accepts(&self, intent: &Intent) -> bool {
        if matches!(intent, Intent::ShowSettingsTab(_)) {
            return true;
        }
        match self.page {
            SettingsPage::Audio(_) => matches!(
                intent,
                Intent::Slide(Slider::Threshold | Slider::Gain | Slider::CueVolume, _)
                    | Intent::Nudge(Slider::Threshold | Slider::Gain | Slider::CueVolume, _)
                    | Intent::SelectInput(_)
                    | Intent::SelectOutput(_)
                    | Intent::SetNoiseReduction(_)
                    | Intent::ToggleEchoCancellation
                    | Intent::ToggleCues
                    | Intent::SetActivation(_)
                    | Intent::StartKeyCapture
                    | Intent::CaptureKey(_)
                    | Intent::CaptureMouse(..)
                    | Intent::ModifiersChanged(_)
                    | Intent::EditShortcut(_)
                    | Intent::ClearShortcut(_)
                    | Intent::StartMicTest
                    | Intent::StopMicTest
            ),
            SettingsPage::Identity(_) => matches!(
                intent,
                Intent::Edit(Field::IdentityPath, _)
                    | Intent::Submit(Field::IdentityPath)
                    | Intent::PathChosen(_)
                    | Intent::ExportIdentity
                    | Intent::ImportIdentity
                    | Intent::ConfirmImport
            ),
            SettingsPage::Logs(_) => matches!(intent, Intent::FilterLogs(_)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ModifierKey::{Control, Shift};

    fn run(steps: &[&[ModifierKey]]) -> ChordStep {
        let mut chord = Chord::Free;
        let mut last = ChordStep::Pending(chord);
        for held in steps {
            last = chord.next(held);
            if let ChordStep::Pending(next) = last {
                chord = next;
            }
        }
        last
    }

    /// F100 : un modificateur seul est retenu à son relâchement ; deux
    /// modificateurs, même relâchés l'un après l'autre, sont refusés.
    #[test]
    fn a_lone_modifier_is_chosen_on_release_and_a_chord_is_refused() {
        assert_eq!(run(&[&[Control], &[]]), ChordStep::Chosen(Control));
        assert_eq!(
            run(&[&[Control]]),
            ChordStep::Pending(Chord::Single(Control))
        );
        assert_eq!(
            run(&[&[Control], &[Control, Shift], &[Control], &[]]),
            ChordStep::Refused
        );
        assert_eq!(run(&[&[Control], &[Shift], &[]]), ChordStep::Refused);
        assert_eq!(run(&[&[]]), ChordStep::Pending(Chord::Free));
    }
}
