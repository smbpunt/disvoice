//! Lecture de la fin du fichier des journaux pendant que l'onglet
//! « Journaux » est affiché (F64) : le même fichier que « Ouvrir le
//! fichier », lu hors des tâches asynchrones.

use super::Engine;
use crate::logs::{LogTail, log_file};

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
                self.model.logs_read(
                    lines.map_err(|error| format!("Fichier des journaux illisible : {error}")),
                );
            }
            Err(error) => self
                .model
                .logs_read(Err(format!("Lecture des journaux interrompue : {error}"))),
        }
    }

    /// Onglet fermé : la lecture s'arrête ; à la prochaine ouverture, elle
    /// repart des derniers octets du fichier (au plus 128 Kio).
    pub(super) fn forget_logs(&mut self) {
        if !self.model.wants_logs() {
            self.log_tail = None;
        }
    }
}
