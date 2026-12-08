//! Lecture de la fin du fichier des journaux pendant que leur vue est
//! affichée (F64, F149) : le même fichier que « Ouvrir le fichier », lu hors
//! des tâches asynchrones. Et l'export de débogage (F148) : archive écrite
//! hors des tâches asynchrones.

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::mpsc;

use super::Engine;
use super::execute::blocking;
use crate::app::debug_export::{self, ExportRequest, Report};
use crate::audio::{Devices, list_devices};
use crate::i18n::SettingsText;
use crate::logs::{LogTail, log_file, log_files};

impl Engine {
    /// Lit les lignes ajoutées au fichier depuis la lecture précédente et
    /// les remet au modèle.
    pub(super) async fn read_logs(&mut self) {
        let mut tail = self
            .log_tail
            .take()
            .unwrap_or_else(|| LogTail::new(log_file(&self.data_dir)));
        let read = tokio::task::spawn_blocking(move || {
            let lines = tail.read_new();
            (tail, lines)
        })
        .await;
        match read {
            Ok((tail, lines)) => {
                self.log_tail = Some(tail);
                let lang = self.model.lang();
                self.model.logs_read(
                    lines.map_err(|error| {
                        SettingsText::LogsUnreadable(error.to_string()).text(lang)
                    }),
                );
            }
            Err(error) => {
                let text = SettingsText::LogsInterrupted(error.to_string());
                self.model.logs_read(Err(text.text(self.model.lang())));
            }
        }
    }

    /// Onglet fermé : la lecture s'arrête ; à la prochaine ouverture, elle
    /// repart des derniers octets du fichier (au plus 128 Kio).
    pub(super) fn forget_logs(&mut self) {
        if !self.model.wants_logs() {
            self.log_tail = None;
        }
    }

    /// Lance l'écriture de l'archive de débogage (F148) dans une tâche à
    /// part : périphériques énumérés à l'instant, résumé, journaux du
    /// dossier du client. La boucle continue pendant ce temps ; le chemin
    /// écrit, ou l'erreur, revient par [`Exports::next`].
    pub(super) fn export_logs(&mut self, request: ExportRequest) {
        let devices = Arc::clone(self.audio.devices());
        let dir = self.data_dir.clone();
        let done = self.exports.done.clone();
        tokio::spawn(async move {
            let result = write_export(request, &devices, dir).await;
            if let Err(error) = &result {
                tracing::warn!("export des journaux impossible : {error}");
            }
            // Moteur arrêté : plus personne pour l'afficher.
            let _ = done.send(result);
        });
    }
}

/// Exports des journaux en cours : chacun rend son issue par ce canal,
/// lu par la boucle du moteur.
pub(super) struct Exports {
    done: mpsc::UnboundedSender<ExportResult>,
    finished: mpsc::UnboundedReceiver<ExportResult>,
}

/// Chemin de l'archive écrite, ou l'erreur expliquée.
type ExportResult = Result<PathBuf, String>;

impl Exports {
    pub(super) fn new() -> Self {
        let (done, finished) = mpsc::unbounded_channel();
        Self { done, finished }
    }

    /// Issue du prochain export terminé.
    pub(super) async fn next(&mut self) -> Option<ExportResult> {
        self.finished.recv().await
    }
}

/// Écrit l'archive dans le dossier choisi ; l'écriture elle-même est un
/// appel bloquant, fait hors des tâches asynchrones.
async fn write_export(
    request: ExportRequest,
    devices: &Arc<Devices>,
    dir: PathBuf,
) -> ExportResult {
    let devices = list_devices(devices)
        .await
        .map_err(|error| error.to_string());
    let summary = debug_export::summary(&Report {
        about: &request.about,
        devices: &devices,
        prefs: &request.prefs,
        servers: &request.servers,
    });
    let stamp = request.zone.file_stamp(chrono::Utc::now());
    let target = request.dir.join(debug_export::file_name(&stamp));
    let written = target.clone();
    blocking(move || debug_export::write_archive(&target, &log_files(&dir), &summary))
        .await
        .map(|()| written)
}
