//! Pont entre la chaîne audio et le gestionnaire de serveurs : trames
//! encodées vers le canal vocal actif, trames reçues vers la lecture. Deux
//! petites tâches, sans verrou partagé : la cible de réception est publiée
//! par un `watch`.

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::audio::VoiceLink;
use crate::servers::{ServerFrame, VoiceIo, VoiceSender};
use crate::voice::IncomingFrame;

/// Où remettre les trames reçues : l'entrée du moteur audio en marche.
type Target = Option<mpsc::Sender<IncomingFrame>>;

/// Pont tenu par le moteur de l'application.
pub(super) struct VoiceBridge {
    outgoing: VoiceSender,
    target: watch::Sender<Target>,
    incoming: JoinHandle<()>,
    pump: Option<JoinHandle<()>>,
}

impl VoiceBridge {
    /// Branche les trames reçues du gestionnaire ; sans moteur audio, elles
    /// sont jetées.
    pub(super) fn new(io: VoiceIo) -> Self {
        let (target, watched) = watch::channel(None);
        let incoming = tokio::spawn(forward_incoming(io.incoming, watched));
        Self {
            outgoing: io.outgoing,
            target,
            incoming,
            pump: None,
        }
    }

    /// Relie un moteur audio qui vient de démarrer.
    pub(super) fn attach(&mut self, link: VoiceLink) {
        self.detach();
        self.target.send_replace(Some(link.incoming));
        let sender = self.outgoing.clone();
        let mut outgoing = link.outgoing;
        self.pump = Some(tokio::spawn(async move {
            while let Some(frame) = outgoing.recv().await {
                sender.send(frame);
            }
        }));
    }

    /// Détache le moteur audio arrêté.
    pub(super) fn detach(&mut self) {
        self.target.send_replace(None);
        if let Some(pump) = self.pump.take() {
            pump.abort();
        }
    }
}

impl Drop for VoiceBridge {
    fn drop(&mut self) {
        self.incoming.abort();
        if let Some(pump) = self.pump.take() {
            pump.abort();
        }
    }
}

/// Remet chaque trame reçue au moteur audio en marche, sans attendre : si
/// sa file est pleine, la trame est perdue (le tampon de gigue masque).
async fn forward_incoming(
    mut frames: mpsc::Receiver<ServerFrame>,
    target: watch::Receiver<Target>,
) {
    while let Some(frame) = frames.recv().await {
        if let Some(engine) = target.borrow().as_ref()
            && engine.try_send(frame.frame).is_err()
        {
            tracing::debug!("file de lecture pleine : trame perdue");
        }
    }
}
