//! Page de réglages à onglets (F61) : audio et micro (F62, F146),
//! raccourcis (F142), apparence (F161, F186), identité (F63), à propos (F147, F148) avec les
//! journaux cachés (F64, F149). Chaque onglet ne laisse passer que ses
//! actions.

use std::path::PathBuf;

use super::super::field_text::Revisions;
use super::super::intent::{
    Field, Intent, LogLevelFilter, ModifierKey, ReplyIntent, SettingsTab, ShortcutAction,
    ShortcutLine, Slider,
};
use super::super::log_view::LogBuffer;
use super::identity::IdentityPanel;
use crate::audio::DeviceInfo;
use crate::i18n::Translated;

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
    Failed(Translated),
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

/// Onglet « Raccourcis » : saisie de la touche de push-to-talk et des
/// raccourcis (F142).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ShortcutsPanel {
    pub(crate) capture: KeyCapture,
    /// Dernière touche refusée pendant la saisie (combinaison, nom
    /// invalide, déjà prise par une autre ligne).
    pub(crate) capture_error: Option<Translated>,
}

/// Export des journaux (F148).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum ExportState {
    /// Rien d'exporté depuis l'ouverture des réglages.
    #[default]
    Idle,
    /// Archive en cours d'écriture.
    Running,
    /// Archive écrite à ce chemin.
    Written(PathBuf),
    /// Échec, expliqué.
    Failed(Translated),
}

/// Onglet affiché et son état.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    Audio,
    Shortcuts(ShortcutsPanel),
    Appearance,
    Identity(IdentityPanel),
    About,
}

/// Page de réglages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SettingsPanel {
    /// Périphériques, énumérés à l'ouverture de la page.
    pub(crate) devices: DeviceList,
    pub(crate) page: SettingsPage,
    /// Export des journaux (F148), gardé d'un onglet à l'autre : son issue
    /// s'affiche au retour sur « À propos ».
    pub(crate) export: ExportState,
    /// Journaux ouverts par le triple clic sur la version (F149) : `None`
    /// jusque-là, puis affichés sous « À propos » jusqu'à la sortie des
    /// réglages.
    logs: Option<LogPanel>,
}

impl SettingsPanel {
    /// Page ouverte sur l'onglet audio.
    pub(crate) fn new() -> Self {
        Self {
            devices: DeviceList::Loading,
            page: SettingsPage::Audio,
            export: ExportState::Idle,
            logs: None,
        }
    }

    /// Onglet affiché.
    pub(crate) fn tab(&self) -> SettingsTab {
        match self.page {
            SettingsPage::Audio => SettingsTab::Audio,
            SettingsPage::Shortcuts(_) => SettingsTab::Shortcuts,
            SettingsPage::Appearance => SettingsTab::Appearance,
            SettingsPage::Identity(_) => SettingsTab::Identity,
            SettingsPage::About => SettingsTab::About,
        }
    }

    /// Change d'onglet ; l'onglet quitté repart de zéro au retour (les
    /// journaux ouverts restent ouverts, relus depuis la fin du fichier).
    pub(crate) fn show(&mut self, tab: SettingsTab, revisions: &mut Revisions) {
        if tab == self.tab() {
            return;
        }
        self.page = match tab {
            SettingsTab::Audio => SettingsPage::Audio,
            SettingsTab::Shortcuts => SettingsPage::Shortcuts(ShortcutsPanel::default()),
            SettingsTab::Appearance => SettingsPage::Appearance,
            SettingsTab::Identity => SettingsPage::Identity(IdentityPanel::new(revisions)),
            SettingsTab::About => {
                // Le suivi du fichier reprend depuis la fin : la vue repart
                // de zéro, comme l'ancien onglet « Journaux ».
                if let Some(logs) = &mut self.logs {
                    *logs = LogPanel::default();
                }
                SettingsPage::About
            }
        };
    }

    /// Ouvre les journaux sous « À propos » (F149) ; déjà ouverts, rien ne
    /// change.
    pub(crate) fn reveal_logs(&mut self) {
        if self.logs.is_none() {
            self.logs = Some(LogPanel::default());
        }
    }

    /// Ligne en cours de saisie dans l'onglet « Raccourcis », s'il y en a
    /// une.
    pub(crate) fn capture_line(&self) -> Option<ShortcutLine> {
        self.shortcuts().and_then(|panel| panel.capture.line())
    }

    fn shortcuts(&self) -> Option<&ShortcutsPanel> {
        match &self.page {
            SettingsPage::Shortcuts(panel) => Some(panel),
            SettingsPage::Audio
            | SettingsPage::Appearance
            | SettingsPage::Identity(_)
            | SettingsPage::About => None,
        }
    }

    /// Onglet « Raccourcis », s'il est affiché.
    pub(crate) fn shortcuts_mut(&mut self) -> Option<&mut ShortcutsPanel> {
        match &mut self.page {
            SettingsPage::Shortcuts(panel) => Some(panel),
            SettingsPage::Audio
            | SettingsPage::Appearance
            | SettingsPage::Identity(_)
            | SettingsPage::About => None,
        }
    }

    /// Onglet « Identité », s'il est affiché.
    pub(crate) fn identity_mut(&mut self) -> Option<&mut IdentityPanel> {
        match &mut self.page {
            SettingsPage::Identity(identity) => Some(identity),
            SettingsPage::Audio
            | SettingsPage::Shortcuts(_)
            | SettingsPage::Appearance
            | SettingsPage::About => None,
        }
    }

    /// Journaux affichés sous « À propos », s'ils le sont.
    pub(crate) fn logs(&self) -> Option<&LogPanel> {
        match self.page {
            SettingsPage::About => self.logs.as_ref(),
            SettingsPage::Audio
            | SettingsPage::Shortcuts(_)
            | SettingsPage::Appearance
            | SettingsPage::Identity(_) => None,
        }
    }

    /// La vue des journaux est-elle affichée ?
    pub(crate) fn logs_shown(&self) -> bool {
        self.logs().is_some()
    }

    /// Journaux affichés sous « À propos », s'ils le sont.
    pub(crate) fn logs_mut(&mut self) -> Option<&mut LogPanel> {
        match self.page {
            SettingsPage::About => self.logs.as_mut(),
            SettingsPage::Audio
            | SettingsPage::Shortcuts(_)
            | SettingsPage::Appearance
            | SettingsPage::Identity(_) => None,
        }
    }

    /// Échap : renonce d'abord à ce que l'onglet a en cours ; `false` s'il
    /// n'y avait rien (la page se ferme alors).
    pub(crate) fn cancel(&mut self) -> bool {
        match &mut self.page {
            SettingsPage::Identity(identity) => identity.cancel(),
            SettingsPage::Shortcuts(shortcuts) => {
                let waiting = shortcuts.capture != KeyCapture::Idle;
                shortcuts.capture = KeyCapture::Idle;
                waiting
            }
            SettingsPage::Audio | SettingsPage::Appearance | SettingsPage::About => false,
        }
    }

    /// L'action est-elle possible sur l'onglet affiché ? Le changement
    /// d'onglet l'est toujours.
    pub(crate) fn accepts(&self, intent: &Intent) -> bool {
        if matches!(intent, Intent::ShowSettingsTab(_)) {
            return true;
        }
        match self.page {
            SettingsPage::Audio => audio_accepts(intent),
            SettingsPage::Shortcuts(_) => matches!(
                intent,
                Intent::StartKeyCapture
                    | Intent::CaptureKey(_)
                    | Intent::CaptureMouse(..)
                    | Intent::ModifiersChanged(_)
                    | Intent::EditShortcut(_)
                    | Intent::ClearShortcut(_)
            ),
            SettingsPage::Appearance => {
                matches!(
                    intent,
                    Intent::SetTheme(_)
                        | Intent::SetLanguage(_)
                        | Intent::Reply(ReplyIntent::ToggleNotice)
                )
            }
            SettingsPage::Identity(_) => matches!(
                intent,
                Intent::Edit(Field::IdentityPath, _)
                    | Intent::Submit(Field::IdentityPath)
                    | Intent::PathChosen(_)
                    | Intent::ExportIdentity
                    | Intent::ImportIdentity
                    | Intent::ConfirmImport
            ),
            SettingsPage::About => matches!(
                intent,
                Intent::ClickVersion(_) | Intent::ExportLogs(_) | Intent::FilterLogs(_)
            ),
        }
    }
}

/// Actions de l'onglet « Audio et micro », réglages avancés compris
/// (F146).
fn audio_accepts(intent: &Intent) -> bool {
    matches!(
        intent,
        Intent::Slide(Slider::Threshold | Slider::Gain | Slider::CueVolume, _)
            | Intent::SelectInput(_)
            | Intent::SelectOutput(_)
            | Intent::SetNoiseReduction(_)
            | Intent::ToggleEchoCancellation
            | Intent::ToggleCues
            | Intent::SetActivation(_)
            | Intent::ToggleAdvancedAudio
            | Intent::StartMicTest
            | Intent::StopMicTest
    )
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
