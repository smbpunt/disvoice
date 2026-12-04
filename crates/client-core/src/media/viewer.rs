//! Partage regardé (F120, F123) : un fil dédié décode les images que la
//! session `screen` juge décodables et publie la dernière pour
//! l'affichage. Une erreur de décodage fait redemander une image clé. Le son
//! du partage ne passe pas par ici : la session le donne directement au
//! moteur audio, qui le joue à son volume.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::JoinHandle;

use tokio::sync::watch;

use super::MediaError;
use super::frame::VideoFrame;
use super::traits::VideoDecoder;
use crate::voice::screen_transport::{ReceivedVideo, ScreenOutlet};

/// Images reçues en attente de décodage (un quart de seconde à 30 images
/// par seconde) ; au-delà, la session attend l'image clé suivante.
const DECODE_QUEUE: usize = 8;

/// Dernière image décodée du partage regardé ; `None` avant la première.
pub type LatestFrame = watch::Receiver<Option<Arc<VideoFrame>>>;

/// Partage regardé : fil de décodage.
pub(crate) struct ShareViewer {
    thread: JoinHandle<()>,
    frames: LatestFrame,
}

impl ShareViewer {
    /// Lance le fil de décodage ; rend la file à donner à la session.
    pub(crate) fn start(
        decoder: Box<dyn VideoDecoder>,
        outlet: ScreenOutlet,
    ) -> Result<(Self, SyncSender<ReceivedVideo>), MediaError> {
        let (queue, received) = sync_channel(DECODE_QUEUE);
        let (latest, frames) = watch::channel(None);
        let thread = std::thread::Builder::new()
            .name("disvoice-share-decoder".into())
            .spawn(move || decode_loop(decoder, &received, &latest, &outlet))
            .map_err(|error| MediaError::Unavailable(error.to_string()))?;
        Ok((Self { thread, frames }, queue))
    }

    /// Dernière image décodée.
    pub(crate) fn frames(&self) -> LatestFrame {
        self.frames.clone()
    }

    /// Attend la fin du fil, qui s'arrête quand la session lâche sa file.
    pub(crate) async fn join(self) {
        let thread = self.thread;
        if tokio::task::spawn_blocking(move || thread.join())
            .await
            .is_err()
        {
            tracing::warn!("arrêt du fil de décodage interrompu");
        }
    }
}

fn decode_loop(
    mut decoder: Box<dyn VideoDecoder>,
    received: &Receiver<ReceivedVideo>,
    latest: &watch::Sender<Option<Arc<VideoFrame>>>,
    outlet: &ScreenOutlet,
) {
    while let Ok(video) = received.recv() {
        match decoder.decode(&video.data) {
            Ok(Some(frame)) => {
                latest.send_replace(Some(Arc::new(frame.with_timestamp(video.timestamp))));
            }
            Ok(None) => {}
            Err(error) => {
                tracing::debug!("décodage d'une image : {error}");
                outlet.decode_failed();
            }
        }
    }
}
