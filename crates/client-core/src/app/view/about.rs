//! "About" tab (F147): version, build, licence, repository,
//! system, data folder; log export (F148); and, after a
//! triple click on the version, the log view of F64 (F149).

use std::path::PathBuf;

use super::super::about::{LICENSE, NAME, REPOSITORY};
use super::super::intent::LogLevelFilter;
use super::super::log_view::LogLine;
use super::super::model::AppModel;
use super::super::panels::SettingsPanel;
use super::super::panels::settings::{ExportState, LogPanel};
use crate::i18n::{Lang, SettingsLabel};

/// "About" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutView {
    /// « Disvoice ».
    pub name: String,
    /// Version ("0.3.0-beta.1"); a triple click on it sends
    /// `Intent::ClickVersion` with the number of clicks.
    pub version: String,
    /// Short commit (7 characters) or "unknown".
    pub commit: String,
    /// Date de construction (UTC).
    pub built_at: String,
    /// « AGPL-3.0-or-later ».
    pub license: String,
    /// Code repository, to open in the browser.
    pub repository: String,
    /// System, its version and the architecture, on one line.
    pub system: String,
    /// Client data folder, to open with "Open folder".
    pub data_dir: PathBuf,
    /// Log export.
    pub export: ExportView,
    /// Log view, opened by the triple click until the settings are
    /// left; nothing announces it before.
    pub logs: Option<LogsView>,
}

/// "Export logs" button and what is displayed under it (F148).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportView {
    /// Button label. A click opens the choice of a folder, then sends
    /// `Intent::ExportLogs` with it; inactive during an export.
    pub label: String,
    /// Where the export stands.
    pub status: ExportStatus,
}

/// Where the log export stands (F148).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportStatus {
    /// Nothing exported since the settings were opened.
    Idle,
    /// Archive being written: the button is inactive.
    Running,
    /// Path of the written archive, under the button.
    Written(String),
    /// Explained failure, under the button.
    Failed(String),
}

/// Client logs (F64), under "About" once opened (F149).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogsView {
    /// Filtre de niveau choisi.
    pub filter: LogLevelFilter,
    /// Lines that pass the filter, the most recent first.
    pub lines: Vec<LogLine>,
    /// File reading impossible.
    pub error: Option<String>,
}

impl LogsView {
    /// Text copied by "Copy": the displayed lines, in the order of the
    /// file.
    pub fn text(&self) -> String {
        let lines: Vec<&str> = self
            .lines
            .iter()
            .rev()
            .map(|line| line.text.as_str())
            .collect();
        lines.join("\n")
    }
}

/// "About" tab from the model and the state of the settings.
pub(super) fn view(model: &AppModel, panel: &SettingsPanel) -> AboutView {
    let build = &model.about.build;
    AboutView {
        name: NAME.to_owned(),
        version: build.version.clone(),
        commit: build.commit.clone(),
        built_at: build.built_at.clone(),
        license: LICENSE.to_owned(),
        repository: REPOSITORY.to_owned(),
        system: model.about.system.label(),
        data_dir: model.data_dir.clone(),
        export: ExportView {
            label: SettingsLabel::ExportLogs.text(model.lang()).to_owned(),
            status: export_status(&panel.export, model.lang()),
        },
        logs: panel.logs().map(logs_view),
    }
}

fn export_status(state: &ExportState, lang: Lang) -> ExportStatus {
    match state {
        ExportState::Idle => ExportStatus::Idle,
        ExportState::Running => ExportStatus::Running,
        ExportState::Written(path) => ExportStatus::Written(path.display().to_string()),
        ExportState::Failed(error) => ExportStatus::Failed(error.text(lang).to_owned()),
    }
}

fn logs_view(panel: &LogPanel) -> LogsView {
    LogsView {
        filter: panel.filter,
        lines: panel.buffer.newest_first(panel.filter),
        error: panel.error.clone(),
    }
}
