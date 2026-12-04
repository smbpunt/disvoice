//! Frontières de la chaîne de partage avec le système (F129) : capture de
//! l'écran ou d'une fenêtre, son du partage, encodeur et décodeur H.264.
//! Définis ici, côté consommateur ; implémentés par `crates/platform`
//! (ScreenCaptureKit et VideoToolbox sous macOS, Windows.Graphics.Capture,
//! WASAPI et Media Foundation sous Windows) et par les faux de test
//! (`media::fake`). Aucun type propre à un système ne les traverse : des
//! images en mémoire ([`VideoFrame`], [`EncodedFrame`]) et des échantillons.
//!
//! Fils d'exécution : une source pousse depuis le fil que lui donne le
//! système (rappel de capture), sans jamais attendre ; l'encodeur et le
//! décodeur sont appelés depuis un fil dédié de `client-core`, jamais depuis
//! une tâche Tokio, et peuvent donc bloquer le temps d'une image.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};

use disvoice_protocol::ShareSource;
use rtrb::{Producer, RingBuffer};
use tokio::sync::watch;

use super::MediaError;
use super::frame::{EncodedFrame, FrameKind, FrameSize, VideoFrame};
use super::pacing::EncoderTarget;

/// Images capturées en attente d'encodage : au-delà, la plus récente est
/// perdue (l'encodeur est en retard, rien ne sert d'en garder plus).
const FRAME_QUEUE: usize = 2;

/// Son du partage tamponné entre le rappel du système et l'encodeur
/// Opus : 200 ms de stéréo à 48 kHz.
const AUDIO_RING_SAMPLES: usize = 2 * 48_000 / 5;

/// Ce qu'est devenue une image poussée dans un [`FrameSink`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// L'image attend l'encodeur.
    Queued,
    /// L'encodeur est en retard : l'image est perdue.
    Dropped,
    /// Le partage est fini : la source peut s'arrêter.
    Closed,
}

/// Où une [`ScreenSource`] pousse ses images. Ne bloque jamais : la file
/// est bornée et n'attend pas de place (une file pleine perd l'image).
/// Appelable depuis un rappel du système de capture, qui n'est pas un
/// rappel audio temps réel : la file de la bibliothèque standard peut y
/// prendre un verrou bref, et l'image arrive déjà allouée.
#[derive(Debug, Clone)]
pub struct FrameSink {
    frames: SyncSender<VideoFrame>,
    dropped: Arc<AtomicU64>,
    ended: Arc<watch::Sender<bool>>,
}

impl FrameSink {
    /// Pousse une image capturée.
    pub fn push(&self, frame: VideoFrame) -> Delivery {
        match self.frames.try_send(frame) {
            Ok(()) => Delivery::Queued,
            Err(TrySendError::Full(_)) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                Delivery::Dropped
            }
            Err(TrySendError::Disconnected(_)) => Delivery::Closed,
        }
    }

    /// La source s'est arrêtée d'elle-même (fenêtre fermée, écran
    /// débranché, arrêt par le système) : la chaîne arrête alors le
    /// partage et l'annonce (F124). Appelable depuis n'importe quel fil,
    /// sans attente ; sans effet après la fin du partage.
    pub fn end(&self) {
        self.ended.send_replace(true);
    }
}

/// Fin « encodeur » d'un [`FrameSink`].
pub(crate) struct FrameQueue {
    pub(crate) frames: Receiver<VideoFrame>,
    pub(crate) dropped: Arc<AtomicU64>,
    /// Passe à `true` quand la source signale sa fin ([`FrameSink::end`]).
    pub(crate) ended: watch::Receiver<bool>,
}

/// File entre une source et le fil d'encodage.
pub(crate) fn frame_queue() -> (FrameSink, FrameQueue) {
    let (frames, receiver) = sync_channel(FRAME_QUEUE);
    let dropped = Arc::new(AtomicU64::new(0));
    let (ended_tx, ended) = watch::channel(false);
    let sink = FrameSink {
        frames,
        dropped: Arc::clone(&dropped),
        ended: Arc::new(ended_tx),
    };
    let queue = FrameQueue {
        frames: receiver,
        dropped,
        ended,
    };
    (sink, queue)
}

/// Où une [`ShareAudioSource`] écrit le son du partage : stéréo entrelacé
/// (gauche, droite), 48 kHz, en `f32` de -1 à 1. La source convertit elle
/// même son format (entiers, canaux séparés) avant d'écrire. Sans
/// allocation ni verrou : appelable depuis un rappel temps réel.
pub struct ShareAudioSink {
    samples: Producer<f32>,
    closed: Arc<AtomicBool>,
}

impl ShareAudioSink {
    /// Écrit des échantillons stéréo entrelacés ; rend le nombre d'images
    /// (paires) écrites. Si l'encodeur ne suit plus, l'excédent est perdu.
    pub fn write(&mut self, interleaved: &[f32]) -> usize {
        let pairs = (interleaved.len() / 2).min(self.samples.slots() / 2);
        let Ok(chunk) = self.samples.write_chunk_uninit(pairs * 2) else {
            return 0;
        };
        chunk.fill_from_iter(interleaved.iter().copied());
        pairs
    }

    /// Le partage est-il fini ? La source peut alors s'arrêter.
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }
}

impl std::fmt::Debug for ShareAudioSink {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ShareAudioSink")
            .finish_non_exhaustive()
    }
}

/// Fin « encodeur » d'un [`ShareAudioSink`].
pub(crate) struct AudioQueue {
    pub(crate) samples: rtrb::Consumer<f32>,
    pub(crate) closed: Arc<AtomicBool>,
}

/// Tampon entre une source de son et le fil d'encodage Opus.
pub(crate) fn audio_queue() -> (ShareAudioSink, AudioQueue) {
    let (producer, consumer) = RingBuffer::new(AUDIO_RING_SAMPLES);
    let closed = Arc::new(AtomicBool::new(false));
    let sink = ShareAudioSink {
        samples: producer,
        closed: Arc::clone(&closed),
    };
    let queue = AudioQueue {
        samples: consumer,
        closed,
    };
    (sink, queue)
}

/// Ce que demande la chaîne à la capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureRequest {
    /// Taille maximale des images : la source garde ses proportions et ne
    /// les agrandit pas ([`FrameSize::fit_within`]). 1080p par défaut,
    /// 1440p en « Source » (F121).
    pub max_size: FrameSize,
    /// Images par seconde visées (30, ou 60 en « Fluide »).
    pub frame_rate: u32,
}

/// Capture d'un écran ou d'une fenêtre, choisi avant (sélecteur du système
/// ou de l'interface). Le curseur est visible dans les images (F121). Lâcher
/// la source arrête la capture.
pub trait ScreenSource: Send {
    /// Écran entier ou fenêtre, annoncé par `start_share`.
    fn kind(&self) -> ShareSource;

    /// Démarre la capture : la source pousse ses images NV12 dans `sink`,
    /// depuis son propre fil, au plus au rythme demandé, jusqu'à ce que
    /// `sink` rende [`Delivery::Closed`] ou qu'elle soit lâchée. La taille
    /// des images peut changer en cours (fenêtre redimensionnée). Une
    /// source qui s'arrête d'elle-même (fenêtre fermée, écran débranché)
    /// le dit par [`FrameSink::end`].
    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError>;
}

/// Son du partage (F122) : celui du système sans la voix de Disvoice pour
/// un écran, celui de la seule application pour une fenêtre. Lâcher la
/// source arrête la capture.
pub trait ShareAudioSource: Send {
    /// Démarre la capture : la source écrit dans `sink` depuis son propre
    /// fil. Une erreur fait partir le partage sans son.
    fn start(&mut self, sink: ShareAudioSink) -> Result<(), MediaError>;
}

/// Encodeur H.264 sans images B (profil Constrained Baseline `42e01f`).
pub trait VideoEncoder: Send {
    /// Encode une image ; `wanted` à [`FrameKind::Key`] force une image clé
    /// (IDR, précédée de SPS et PPS), [`FrameKind::Delta`] laisse
    /// l'encodeur choisir. Rend l'image encodée prête, ou `None` si l'encodeur
    /// l'a sautée (régulation du débit) ou la rendra plus tard. Une
    /// implémentation asynchrone peut rendre ici une image d'un appel
    /// précédent, une au plus par appel. Une image d'une autre taille que
    /// la précédente commence par une image clé.
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError>;

    /// Débit et rythme visés, appliqués dès l'image suivante.
    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError>;
}

/// Décodeur H.264.
pub trait VideoDecoder: Send {
    /// Décode une image reçue (Annex B, telle que rendue par un
    /// [`VideoEncoder`]) ; rend l'image décodée, ou `None` si le décodeur
    /// n'a encore rien à montrer. Une erreur fait redemander une image clé.
    /// L'horodatage de l'image rendue est remplacé par celui du réseau.
    fn decode(&mut self, data: &[u8]) -> Result<Option<VideoFrame>, MediaError>;
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::media::frame::ColorRange;

    #[test]
    fn a_late_encoder_loses_frames_instead_of_blocking_the_source() {
        let (sink, queue) = frame_queue();
        let size = FrameSize::new(2, 2).unwrap();
        let frame = VideoFrame::new(size, ColorRange::Full, Duration::ZERO, vec![0; 6]).unwrap();
        assert_eq!(sink.push(frame.clone()), Delivery::Queued);
        assert_eq!(sink.push(frame.clone()), Delivery::Queued);
        assert_eq!(sink.push(frame.clone()), Delivery::Dropped);
        assert_eq!(queue.dropped.load(Ordering::Relaxed), 1);
        assert!(queue.frames.try_recv().is_ok());
        assert!(!*queue.ended.borrow());
        sink.clone().end();
        assert!(*queue.ended.borrow());
        drop(queue);
        assert_eq!(sink.push(frame), Delivery::Closed);
        // Sans effet une fois le partage fini.
        sink.end();
    }

    #[test]
    fn audio_is_written_by_whole_stereo_pairs() {
        let (mut sink, mut queue) = audio_queue();
        assert_eq!(sink.write(&[0.1, 0.2, 0.3]), 1);
        assert_eq!(queue.samples.slots(), 2);
        let filler = vec![0.0; AUDIO_RING_SAMPLES * 2];
        let written = sink.write(&filler);
        assert_eq!(written * 2 + 2, AUDIO_RING_SAMPLES);
        assert_eq!(sink.write(&[0.5, 0.5]), 0);
        assert_eq!(queue.samples.pop(), Ok(0.1));
        assert!(!sink.is_closed());
        queue.closed.store(true, Ordering::Relaxed);
        assert!(sink.is_closed());
    }
}
