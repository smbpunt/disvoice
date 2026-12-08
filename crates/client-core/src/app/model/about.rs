//! Onglet « À propos » : construction et système donnés au lancement
//! (F147), export des journaux (F148) et triple clic sur la version qui
//! ouvre la vue des journaux (F149).

use std::path::PathBuf;

use super::super::about::AboutInfo;
use super::super::command::Command;
use super::super::debug_export::{ExportRequest, ServerLine};
use super::super::describe;
use super::super::panels::settings::ExportState;
use super::AppModel;
use crate::i18n::{SettingsText, Translated};

/// Nombre de clics rapprochés sur la version qui ouvre les journaux (F149).
const REVEAL_CLICKS: usize = 3;

impl AppModel {
    /// Construction, système et dossier des données, donnés au lancement.
    pub(crate) fn set_about(&mut self, about: AboutInfo, data_dir: PathBuf) {
        self.about = about;
        self.data_dir = data_dir;
    }

    /// Clic sur la version (F149) : au troisième clic rapproché, la vue des
    /// journaux s'ouvre sous la page, jusqu'à la sortie des réglages.
    pub(super) fn click_version(&mut self, clicks: usize) -> Vec<Command> {
        if clicks >= REVEAL_CLICKS
            && let Some(settings) = self.settings_mut()
        {
            settings.reveal_logs();
        }
        Vec::new()
    }

    /// Dossier choisi pour l'export (F148) : l'archive s'écrit à part ;
    /// un seul export à la fois.
    pub(super) fn export_logs(&mut self, dir: PathBuf) -> Vec<Command> {
        let request = ExportRequest {
            dir,
            about: self.about.clone(),
            prefs: self.prefs.clone(),
            servers: self.server_lines(),
            zone: self.zone,
        };
        let Some(settings) = self.settings_mut() else {
            return Vec::new();
        };
        if settings.export == ExportState::Running {
            return Vec::new();
        }
        settings.export = ExportState::Running;
        vec![Command::ExportLogs(Box::new(request))]
    }

    /// Fin de l'export : le chemin écrit ou l'erreur, sous le bouton
    /// (F148), si les réglages sont encore ouverts.
    pub(crate) fn logs_exported(&mut self, result: Result<PathBuf, String>) {
        if let Some(settings) = self.settings_mut() {
            settings.export = match result {
                Ok(path) => ExportState::Written(path),
                Err(error) => ExportState::Failed(Translated::new(|lang| {
                    SettingsText::ExportFailed(error.clone()).text(lang)
                })),
            };
        }
    }

    /// Serveurs de la barre, pour le résumé : adresse, pseudo et état de
    /// la connexion, jamais de mot de passe.
    fn server_lines(&self) -> Vec<ServerLine> {
        self.slots
            .iter()
            .map(|slot| ServerLine {
                address: slot.saved.address.to_string(),
                nickname: slot.saved.nickname.to_string(),
                status: describe::status(&slot.status, self.zone),
            })
            .collect()
    }
}
