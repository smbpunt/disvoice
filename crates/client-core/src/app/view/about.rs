//! Onglet « À propos » (F147) : version, construction, licence, dépôt,
//! système, dossier des données ; export des journaux (F148) ; et, après un
//! triple clic sur la version, la vue des journaux de F64 (F149).

use std::path::PathBuf;

use super::super::about::{LICENSE, NAME, REPOSITORY};
use super::super::intent::LogLevelFilter;
use super::super::log_view::LogLine;
use super::super::model::AppModel;
use super::super::panels::SettingsPanel;
use super::super::panels::settings::{ExportState, LogPanel};
use crate::i18n::{Lang, SettingsLabel};

/// Onglet « À propos ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutView {
    /// « Disvoice ».
    pub name: String,
    /// Version (« 0.3.0-beta.1 ») ; un triple clic dessus envoie
    /// `Intent::ClickVersion` avec le nombre de clics.
    pub version: String,
    /// Commit court (7 caractères) ou « inconnu ».
    pub commit: String,
    /// Date de construction (UTC).
    pub built_at: String,
    /// « AGPL-3.0-or-later ».
    pub license: String,
    /// Dépôt du code, à ouvrir dans le navigateur.
    pub repository: String,
    /// Système, sa version et l'architecture, sur une ligne.
    pub system: String,
    /// Dossier des données du client, à ouvrir par « Ouvrir le dossier ».
    pub data_dir: PathBuf,
    /// Export des journaux.
    pub export: ExportView,
    /// Vue des journaux, ouverte par le triple clic jusqu'à la sortie des
    /// réglages ; rien ne l'annonce avant.
    pub logs: Option<LogsView>,
}

/// Bouton « Exporter les journaux » et ce qui s'affiche dessous (F148).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportView {
    /// Libellé du bouton. Un clic ouvre le choix d'un dossier, puis envoie
    /// `Intent::ExportLogs` avec lui ; inactif pendant un export.
    pub label: String,
    /// Où en est l'export.
    pub status: ExportStatus,
}

/// Où en est l'export des journaux (F148).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportStatus {
    /// Rien d'exporté depuis l'ouverture des réglages.
    Idle,
    /// Archive en cours d'écriture : le bouton est inactif.
    Running,
    /// Chemin de l'archive écrite, sous le bouton.
    Written(String),
    /// Échec expliqué, sous le bouton.
    Failed(String),
}

/// Journaux du client (F64), sous « À propos » une fois ouverts (F149).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogsView {
    /// Filtre de niveau choisi.
    pub filter: LogLevelFilter,
    /// Lignes qui passent le filtre, la plus récente en tête.
    pub lines: Vec<LogLine>,
    /// Lecture du fichier impossible.
    pub error: Option<String>,
}

impl LogsView {
    /// Texte copié par « Copier » : les lignes affichées, dans l'ordre du
    /// fichier.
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

/// Onglet « À propos » d'après le modèle et l'état des réglages.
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
