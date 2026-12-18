//! Last visit (F167): the instant of launch, then that of
//! closing, saved in `interface.json`. The interface waits for
//! the write before quitting, and for that of the pinned fingerprints.

use disvoice_protocol::Timestamp;
use tokio::sync::{mpsc, oneshot};

use super::Engine;
use crate::app::command::Command;
use crate::app::interface_prefs::InterfacePrefs;

/// Closing of the client, cloneable for the interface's closing
/// handler.
#[derive(Clone)]
pub struct Closing(mpsc::UnboundedSender<oneshot::Sender<()>>);

impl Closing {
    pub(super) fn new(visits: mpsc::UnboundedSender<oneshot::Sender<()>>) -> Self {
        Self(visits)
    }

    /// Saves the present instant as the last visit (F167); ends
    /// once the file is written, the pinned fingerprints too (F132), or
    /// right away if the engine is stopped.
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

/// Present instant, in milliseconds UTC.
pub(super) fn now() -> Timestamp {
    Timestamp(chrono::Utc::now().timestamp_millis())
}

impl Engine {
    /// Closing of the client (F167): the instant becomes the last visit,
    /// recorded before answering the interface that waits to quit, like the
    /// fingerprints pinned but not yet written (F132).
    pub(super) async fn record_visit(&mut self, done: oneshot::Sender<()>) -> Vec<Command> {
        let commands = self.model.visit_recorded(now());
        self.execute(commands).await;
        self.manager.flush_known().await;
        let _ = done.send(());
        Vec::new()
    }

    /// Saves the last visit. A failure is only logged: the date
    /// is not a user setting, and the launch banner
    /// (audio settings replaced) stays displayed.
    pub(super) async fn save_visit(&mut self, prefs: InterfacePrefs) {
        let dir = self.data_dir.clone();
        match tokio::task::spawn_blocking(move || prefs.save(&dir)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!("{error}: last visit not saved"),
            Err(_) => tracing::warn!("last visit not saved: write interrupted"),
        }
    }
}
