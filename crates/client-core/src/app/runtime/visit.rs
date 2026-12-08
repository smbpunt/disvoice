//! Dernière visite (F167) : l'instant du lancement, puis celui de la
//! fermeture, enregistrés dans `interface.json`. L'interface attend
//! l'écriture avant de quitter.

use disvoice_protocol::Timestamp;
use tokio::sync::{mpsc, oneshot};

use super::Engine;
use crate::app::command::Command;
use crate::app::interface_prefs::InterfacePrefs;

/// Fermeture du client, clonable pour le gestionnaire de fermeture de
/// l'interface.
#[derive(Clone)]
pub struct Closing(mpsc::UnboundedSender<oneshot::Sender<()>>);

impl Closing {
    pub(super) fn new(visits: mpsc::UnboundedSender<oneshot::Sender<()>>) -> Self {
        Self(visits)
    }

    /// Enregistre l'instant présent comme dernière visite (F167) ; se
    /// termine une fois le fichier écrit, ou tout de suite si le moteur est
    /// arrêté.
    pub fn record_visit(&self) -> impl Future<Output = ()> + use<> {
        let (done, written) = oneshot::channel();
        let sent = self.0.send(done).is_ok();
        async move {
            if sent {
                let _ = written.await;
            }
        }
    }
}

/// Instant présent, en millisecondes UTC.
pub(super) fn now() -> Timestamp {
    Timestamp(chrono::Utc::now().timestamp_millis())
}

impl Engine {
    /// Fermeture du client (F167) : l'instant devient la dernière visite,
    /// enregistrée avant de répondre à l'interface qui attend pour quitter.
    pub(super) async fn record_visit(&mut self, done: oneshot::Sender<()>) -> Vec<Command> {
        let commands = self.model.visit_recorded(now());
        self.execute(commands).await;
        let _ = done.send(());
        Vec::new()
    }

    /// Écrit la dernière visite. Un échec n'est que journalisé : la date
    /// n'est pas un réglage de l'utilisateur, et le bandeau du lancement
    /// (réglages audio remplacés) reste affiché.
    pub(super) async fn save_visit(&mut self, prefs: InterfacePrefs) {
        let dir = self.data_dir.clone();
        match tokio::task::spawn_blocking(move || prefs.save(&dir)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!("{error} : dernière visite non enregistrée"),
            Err(_) => tracing::warn!("dernière visite non enregistrée : écriture interrompue"),
        }
    }
}
