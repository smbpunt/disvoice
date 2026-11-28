//! Page de réglages à onglets (F61) : audio et micro (F62), identité
//! (F63), journaux (F64). Chaque onglet ne laisse passer que ses actions.

use super::super::field_text::Revisions;
use super::super::intent::{Field, Intent, LogLevelFilter, SettingsTab, Slider};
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

/// Onglet affiché et son état.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    Audio,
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
            page: SettingsPage::Audio,
        }
    }

    /// Onglet affiché.
    pub(crate) fn tab(&self) -> SettingsTab {
        match self.page {
            SettingsPage::Audio => SettingsTab::Audio,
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
            SettingsTab::Audio => SettingsPage::Audio,
            SettingsTab::Identity => SettingsPage::Identity(IdentityPanel::new(revisions)),
            SettingsTab::Logs => SettingsPage::Logs(LogPanel::default()),
        };
    }

    /// Onglet « Identité », s'il est affiché.
    pub(crate) fn identity_mut(&mut self) -> Option<&mut IdentityPanel> {
        match &mut self.page {
            SettingsPage::Identity(identity) => Some(identity),
            SettingsPage::Audio | SettingsPage::Logs(_) => None,
        }
    }

    /// Onglet « Journaux », s'il est affiché.
    pub(crate) fn logs_mut(&mut self) -> Option<&mut LogPanel> {
        match &mut self.page {
            SettingsPage::Logs(logs) => Some(logs),
            SettingsPage::Audio | SettingsPage::Identity(_) => None,
        }
    }

    /// Échap : renonce d'abord à ce que l'onglet a en cours ; `false` s'il
    /// n'y avait rien (la page se ferme alors).
    pub(crate) fn cancel(&mut self) -> bool {
        match &mut self.page {
            SettingsPage::Identity(identity) => identity.cancel(),
            SettingsPage::Audio | SettingsPage::Logs(_) => false,
        }
    }

    /// L'action est-elle possible sur l'onglet affiché ? Le changement
    /// d'onglet l'est toujours.
    pub(crate) fn accepts(&self, intent: &Intent) -> bool {
        if matches!(intent, Intent::ShowSettingsTab(_)) {
            return true;
        }
        match self.page {
            SettingsPage::Audio => matches!(
                intent,
                Intent::Slide(Slider::Threshold | Slider::Gain | Slider::CueVolume, _)
                    | Intent::Nudge(Slider::Threshold | Slider::Gain | Slider::CueVolume, _)
                    | Intent::SelectInput(_)
                    | Intent::SelectOutput(_)
                    | Intent::ToggleNoiseSuppression
                    | Intent::ToggleEchoCancellation
                    | Intent::ToggleCues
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
