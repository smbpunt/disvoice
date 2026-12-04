//! Partage émis (F117, F121, F122) : capture démarrée avant l'annonce, puis
//! deux fils dédiés, jamais une tâche Tokio, puisque l'encodage bloque.
//!
//! - Fil vidéo : image capturée → rythme ([`FrameGate`]) → encodeur réglé
//!   par [`Pacing`] → session `screen`. Une image clé est forcée à
//!   l'ouverture de la session, sur demande du serveur, et après toute image
//!   encodée qui n'est pas partie (la suite ne se décoderait pas).
//! - Fil du son : stéréo 48 kHz de la source → Opus stéréo 128 kbit/s →
//!   session. Ni annulation d'écho, ni réduction de bruit.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use disvoice_protocol::{ShareAudio, ShareSource, VideoBitrate};

use super::pacing::{EncoderTarget, FrameGate, KeyframeVerdict, Pacing, ShareQuality};
use super::share::{FramePlan, OutgoingShare, announced_audio};
use super::traits::{
    AudioQueue, CaptureRequest, FrameQueue, ScreenSource, ShareAudioSource, VideoEncoder,
    audio_queue, frame_queue,
};
use super::{FrameKind, MediaError};
use crate::audio::codec::{STEREO_FRAME_SAMPLES, ShareAudioEncoder};
use crate::voice::OutgoingFrame;
use crate::voice::screen_transport::{ScreenOutlet, SenderSignals};

/// Attente maximale d'une image avant de revérifier l'arrêt.
const FRAME_WAIT: Duration = Duration::from_millis(100);

/// Pause du fil du son quand une trame n'est pas encore complète.
const AUDIO_POLL: Duration = Duration::from_millis(5);

/// Ce qu'il faut pour partager, fourni par l'implémentation du système
/// (`crates/platform`) ou par les faux de test.
pub struct ShareInputs {
    /// Écran ou fenêtre choisi.
    pub screen: Box<dyn ScreenSource>,
    /// Son du partage ; `None` si le système ne sait pas le capturer
    /// (F122).
    pub audio: Option<Box<dyn ShareAudioSource>>,
    /// Encodeur H.264.
    pub encoder: Box<dyn VideoEncoder>,
    /// Qualité choisie (F121).
    pub quality: ShareQuality,
}

/// Capture démarrée, pas encore reliée à la session : de quoi annoncer le
/// partage (`start_share`) avec le son réellement capturé.
pub struct PreparedShare {
    kind: ShareSource,
    quality: ShareQuality,
    screen: Box<dyn ScreenSource>,
    audio: Option<(Box<dyn ShareAudioSource>, AudioQueue)>,
    frames: FrameQueue,
    encoder: Box<dyn VideoEncoder>,
}

impl PreparedShare {
    /// Démarre la capture de l'image et du son, hors des tâches Tokio (le
    /// système peut prendre son temps). Si le son ne démarre pas, le
    /// partage part sans son.
    pub async fn start(inputs: ShareInputs) -> Result<Self, MediaError> {
        tokio::task::spawn_blocking(move || Self::start_blocking(inputs))
            .await
            .map_err(|_| MediaError::Stopped)?
    }

    fn start_blocking(inputs: ShareInputs) -> Result<Self, MediaError> {
        let ShareInputs {
            mut screen,
            audio,
            encoder,
            quality,
        } = inputs;
        let (sink, frames) = frame_queue();
        let request = CaptureRequest {
            max_size: quality.definition.max_size(),
            frame_rate: quality.smoothness.frame_rate(),
        };
        screen.start(request, sink)?;
        let audio = audio.and_then(|mut source| {
            let (sink, queue) = audio_queue();
            match source.start(sink) {
                Ok(()) => Some((source, queue)),
                Err(error) => {
                    tracing::warn!("partage sans son : {error}");
                    None
                }
            }
        });
        Ok(Self {
            kind: screen.kind(),
            quality,
            screen,
            audio,
            frames,
            encoder,
        })
    }

    /// Écran ou fenêtre, à annoncer par `start_share`.
    pub fn source(&self) -> ShareSource {
        self.kind
    }

    /// Avec ou sans son, à annoncer par `start_share` (F122).
    pub fn audio(&self) -> ShareAudio {
        announced_audio(self.audio.is_some())
    }
}

impl std::fmt::Debug for PreparedShare {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PreparedShare")
            .field("kind", &self.kind)
            .field("quality", &self.quality)
            .field("audio", &self.audio())
            .finish_non_exhaustive()
    }
}

/// Partage émis en cours : sources et fils d'encodage.
pub(crate) struct ShareSender {
    stop: Arc<AtomicBool>,
    cap: Arc<AtomicU32>,
    video: JoinHandle<()>,
    audio: Option<JoinHandle<()>>,
    /// Gardées vivantes : les lâcher arrête la capture.
    sources: (Box<dyn ScreenSource>, Option<Box<dyn ShareAudioSource>>),
}

impl ShareSender {
    /// Lance les fils d'encodage vers `outlet`, sous le plafond `cap` ;
    /// `signals` vient de la session.
    pub(crate) fn start(
        prepared: PreparedShare,
        outlet: &ScreenOutlet,
        signals: Arc<SenderSignals>,
        cap: VideoBitrate,
    ) -> Result<Self, MediaError> {
        let stop = Arc::new(AtomicBool::new(false));
        let cap_kbps = Arc::new(AtomicU32::new(cap.kbps()));
        let (audio_source, audio_queue) = match prepared.audio {
            Some((source, queue)) => (Some(source), Some(queue)),
            None => (None, None),
        };
        let audio = audio_queue
            .map(|queue| {
                let encoder = ShareAudioEncoder::new()?;
                let worker = AudioWorker {
                    queue,
                    encoder,
                    outlet: outlet.clone(),
                    stop: Arc::clone(&stop),
                };
                spawn("disvoice-share-audio", move || worker.run())
            })
            .transpose()?;
        let worker = VideoWorker {
            frames: prepared.frames,
            encoder: prepared.encoder,
            outlet: outlet.clone(),
            signals,
            cap: Arc::clone(&cap_kbps),
            stop: Arc::clone(&stop),
            pacing: Pacing::new(prepared.quality.smoothness, cap),
            share: OutgoingShare::default(),
            gate: FrameGate::default(),
            target: None,
        };
        let video = spawn("disvoice-share-video", move || worker.run())?;
        Ok(Self {
            stop,
            cap: cap_kbps,
            video,
            audio,
            sources: (prepared.screen, audio_source),
        })
    }

    /// Nouveau plafond du serveur (`share_bitrate_changed`).
    pub(crate) fn set_cap(&self, cap: VideoBitrate) {
        self.cap.store(cap.kbps(), Ordering::Relaxed);
    }

    /// Arrête la capture et les fils, sans bloquer la tâche appelante.
    pub(crate) async fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        let Self {
            video,
            audio,
            sources,
            ..
        } = self;
        let joined = tokio::task::spawn_blocking(move || {
            // Lâcher les sources arrête la capture du système.
            drop(sources);
            let _ = video.join();
            if let Some(audio) = audio {
                let _ = audio.join();
            }
        })
        .await;
        if joined.is_err() {
            tracing::warn!("arrêt des fils du partage interrompu");
        }
    }
}

fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> Result<JoinHandle<()>, MediaError> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(body)
        .map_err(|error| MediaError::Unavailable(error.to_string()))
}

/// Fil vidéo : capture → encodeur → session.
struct VideoWorker {
    frames: FrameQueue,
    encoder: Box<dyn VideoEncoder>,
    outlet: ScreenOutlet,
    signals: Arc<SenderSignals>,
    cap: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    pacing: Pacing,
    share: OutgoingShare,
    gate: FrameGate,
    target: Option<EncoderTarget>,
}

impl VideoWorker {
    fn run(mut self) {
        while !self.stop.load(Ordering::Relaxed) && !self.outlet.is_closed() {
            match self.frames.frames.recv_timeout(FRAME_WAIT) {
                Ok(frame) => self.process(&frame),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let dropped = self.frames.dropped.load(Ordering::Relaxed);
        tracing::debug!("partage arrêté ; {dropped} images perdues avant l'encodeur");
    }

    /// Lit les signaux de la session et règle l'encodeur.
    fn refresh(&mut self, now: Instant) -> EncoderTarget {
        self.share
            .set_connected(self.signals.connected.load(Ordering::Relaxed));
        if self.signals.keyframe.swap(false, Ordering::Relaxed) {
            self.share.keyframe_requested();
        }
        match self.signals.estimate_kbps.load(Ordering::Relaxed) {
            0 => {}
            estimate => self.pacing.set_estimate(estimate),
        }
        if let Ok(cap) = VideoBitrate::from_kbps(self.cap.load(Ordering::Relaxed)) {
            self.pacing.set_cap(cap);
        }
        let target = self.pacing.target(now);
        if self.target != Some(target) {
            match self.encoder.set_target(target) {
                Ok(()) => self.target = Some(target),
                Err(error) => tracing::warn!("réglage de l'encodeur : {error}"),
            }
        }
        target
    }

    fn process(&mut self, frame: &super::VideoFrame) {
        let now = Instant::now();
        let target = self.refresh(now);
        let FramePlan::Encode { keyframe } = self.share.plan() else {
            return;
        };
        if !self.gate.admit(frame.timestamp(), target.frame_rate) && !keyframe {
            return;
        }
        let wanted = if keyframe {
            FrameKind::Key
        } else {
            FrameKind::Delta
        };
        match self.encoder.encode(frame, wanted) {
            Ok(Some(encoded)) => self.send(encoded, now),
            Ok(None) => {}
            Err(error) => {
                tracing::warn!("encodage d'une image : {error}");
                self.share.keyframe_lost();
            }
        }
    }

    fn send(&mut self, encoded: super::EncodedFrame, now: Instant) {
        let keyframe = encoded.is_keyframe();
        if keyframe {
            let verdict = self.pacing.judge_keyframe(encoded.data().len(), now);
            if verdict == KeyframeVerdict::Drop {
                tracing::debug!(
                    "image clé de {} octets, trop grosse pour le plafond : refaite",
                    encoded.data().len()
                );
                self.share.keyframe_lost();
                return;
            }
        }
        if self.outlet.video(encoded) {
            self.share.sent(keyframe);
        } else {
            // La suite ne se décoderait pas sans cette image.
            self.share.keyframe_lost();
        }
    }
}

/// Fil du son : source → Opus stéréo → session.
struct AudioWorker {
    queue: AudioQueue,
    encoder: ShareAudioEncoder,
    outlet: ScreenOutlet,
    stop: Arc<AtomicBool>,
}

impl AudioWorker {
    fn run(mut self) {
        let mut frame = [0.0; STEREO_FRAME_SAMPLES];
        let mut sequence = 0u64;
        while !self.stop.load(Ordering::Relaxed) && !self.outlet.is_closed() {
            let Ok(chunk) = self.queue.samples.read_chunk(STEREO_FRAME_SAMPLES) else {
                std::thread::sleep(AUDIO_POLL);
                continue;
            };
            let (first, second) = chunk.as_slices();
            frame[..first.len()].copy_from_slice(first);
            frame[first.len()..].copy_from_slice(second);
            chunk.commit_all();
            match self.encoder.encode(&frame) {
                Ok(packet) => {
                    let payload = packet.to_vec();
                    // Session en retard : la trame est perdue, comme un
                    // paquet en retard.
                    self.outlet.audio(OutgoingFrame { sequence, payload });
                }
                Err(error) => tracing::debug!("encodage du son du partage : {error}"),
            }
            sequence += 1;
        }
        self.queue.closed.store(true, Ordering::Relaxed);
    }
}
