//! "About" tab: build and system given at launch
//! (F147), log export (F148) and triple click on the version that
//! opens the log view (F149).

use std::path::PathBuf;

use super::super::about::AboutInfo;
use super::super::command::Command;
use super::super::debug_export::{ExportRequest, ServerLine};
use super::super::describe;
use super::super::panels::settings::ExportState;
use super::AppModel;
use crate::i18n::{SettingsText, Translated};

/// Number of close clicks on the version that opens the logs (F149).
const REVEAL_CLICKS: usize = 3;

impl AppModel {
    /// Build, system and data folder, given at launch.
    pub(crate) fn set_about(&mut self, about: AboutInfo, data_dir: PathBuf) {
        self.about = about;
        self.data_dir = data_dir;
    }

    /// Click on the version (F149): on the third close click, the log
    /// view opens under the page, until the settings are left.
    pub(super) fn click_version(&mut self, clicks: usize) -> Vec<Command> {
        if clicks >= REVEAL_CLICKS
            && let Some(settings) = self.settings_mut()
        {
            settings.reveal_logs();
        }
        Vec::new()
    }

    /// Folder chosen for the export (F148): the archive is written apart;
    /// only one export at a time.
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

    /// End of the export: the written path or the error, under the button
    /// (F148), if the settings are still open.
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

    /// Added servers, for the summary: address, nickname and connection
    /// state, never a password.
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
