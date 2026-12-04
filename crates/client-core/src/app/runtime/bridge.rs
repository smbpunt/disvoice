//! Pont entre la chaîne audio et le gestionnaire de serveurs : trames
//! encodées vers le canal vocal actif, trames reçues vers la lecture, et
//! son du partage regardé (F122) vers la lecture. De petites tâches, sans
//! verrou partagé : les cibles de réception sont publiées par des `watch`.

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::audio::VoiceLink;
use crate::servers::{ServerFrame, VoiceIo, VoiceSender};
use crate::voice::IncomingFrame;

/// Où remettre les trames reçues : l'entrée du moteur audio en marche.
type Target = Option<mpsc::Sender<IncomingFrame>>;

/// Trames du son du partage en attente (une seconde et demie).
const SHARE_FRAMES: usize = 64;

/// Pont tenu par le moteur de l'application.
pub(super) struct VoiceBridge {
    outgoing: VoiceSender,
    target: watch::Sender<Target>,
    incoming: JoinHandle<()>,
    pump: Option<JoinHandle<()>>,
    /// Entrée stable du son du partage regardé : la chaîne de partage n'a
    /// pas à suivre les démarrages du moteur audio.
    share: mpsc::Sender<IncomingFrame>,
    share_target: watch::Sender<Target>,
    share_forward: JoinHandle<()>,
}

impl VoiceBridge {
    /// Branche les trames reçues du gestionnaire ; sans moteur audio, elles
    /// sont jetées.
    pub(super) fn new(io: VoiceIo) -> Self {
        let (target, watched) = watch::channel(None);
        let incoming = tokio::spawn(forward_incoming(io.incoming, watched));
        let (share, share_frames) = mpsc::channel(SHARE_FRAMES);
        let (share_target, share_watched) = watch::channel(None);
        let share_forward = tokio::spawn(forward_share(share_frames, share_watched));
        Self {
            outgoing: io.outgoing,
            target,
            incoming,
            pump: None,
            share,
            share_target,
            share_forward,
        }
    }

    /// Entrée du son du partage regardé, jouée par le moteur audio en
    /// marche ; sans moteur, les trames sont jetées.
    pub(super) fn share_audio(&self) -> mpsc::Sender<IncomingFrame> {
        self.share.clone()
    }

    /// Relie un moteur audio qui vient de démarrer.
    pub(super) fn attach(&mut self, link: VoiceLink) {
        self.detach();
        self.target.send_replace(Some(link.incoming));
        self.share_target.send_replace(Some(link.share));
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
        self.share_target.send_replace(None);
        if let Some(pump) = self.pump.take() {
            pump.abort();
        }
    }
}

impl Drop for VoiceBridge {
    fn drop(&mut self) {
        self.incoming.abort();
        self.share_forward.abort();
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
        deliver(&target, frame.frame);
    }
}

/// Même chose pour le son du partage regardé.
async fn forward_share(mut frames: mpsc::Receiver<IncomingFrame>, target: watch::Receiver<Target>) {
    while let Some(frame) = frames.recv().await {
        deliver(&target, frame);
    }
}

fn deliver(target: &watch::Receiver<Target>, frame: IncomingFrame) {
    if let Some(engine) = target.borrow().as_ref()
        && engine.try_send(frame).is_err()
    {
        tracing::debug!("file de lecture pleine : trame perdue");
    }
}
