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
use tokio::sync::watch;

use super::pacing::{EncoderTarget, FrameGate, KeyframeVerdict, Pacing, ShareQuality};
use super::share::{FramePlan, OutgoingShare, announced_audio};
use super::traits::{
    AudioQueue, CaptureRequest, FrameQueue, ScreenSource, ShareAudioSource, VideoEncoder,
    audio_queue, frame_queue,
};
use super::{FrameKind, MediaError};
use crate::audio::codec::ShareAudioEncoder;
use crate::voice::screen_transport::{ScreenOutlet, SenderSignals};

mod audio;

use audio::AudioWorker;

/// Attente maximale d'une image avant de revérifier l'arrêt.
const FRAME_WAIT: Duration = Duration::from_millis(100);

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

/// État d'un partage émis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendState {
    /// Les images partent (ou partiront dès la session établie).
    Sending,
    /// Les images clés restent plus grosses qu'une seconde de plafond du
    /// serveur, même au débit le plus bas : le serveur ne les relaierait
    /// pas, le partage ne peut pas partir à ce plafond (F125).
    TooLargeForCap,
}

/// Sources d'un partage : l'image, et le son s'il a démarré.
type Sources = (Box<dyn ScreenSource>, Option<Box<dyn ShareAudioSource>>);

/// Partage émis en cours : sources et fils d'encodage. Lâché sans
/// [`Self::stop`] (ou à moitié construit), il arrête quand même ses fils,
/// sans les attendre.
pub(crate) struct ShareSender {
    stop: Arc<AtomicBool>,
    cap: Arc<AtomicU32>,
    blocked: Arc<AtomicBool>,
    video: Option<JoinHandle<()>>,
    audio: Option<JoinHandle<()>>,
    /// Gardées vivantes : les lâcher arrête la capture.
    sources: Option<Sources>,
    /// Fin de la source signalée par elle-même ([`super::FrameSink::end`]).
    ended: watch::Receiver<bool>,
}

impl ShareSender {
    /// Lance les fils d'encodage vers `outlet`, sous le plafond `cap` ;
    /// `signals` vient de la session. Si un fil ne démarre pas, ceux déjà
    /// lancés s'arrêtent.
    pub(crate) fn start(
        prepared: PreparedShare,
        outlet: &ScreenOutlet,
        signals: Arc<SenderSignals>,
        cap: VideoBitrate,
    ) -> Result<Self, MediaError> {
        let (audio_source, audio_queue) = match prepared.audio {
            Some((source, queue)) => (Some(source), Some(queue)),
            None => (None, None),
        };
        let mut sender = Self {
            ended: prepared.frames.ended.clone(),
            stop: Arc::new(AtomicBool::new(false)),
            cap: Arc::new(AtomicU32::new(cap.kbps())),
            blocked: Arc::new(AtomicBool::new(false)),
            video: None,
            audio: None,
            sources: Some((prepared.screen, audio_source)),
        };
        if let Some(queue) = audio_queue {
            let worker = AudioWorker {
                queue,
                encoder: ShareAudioEncoder::new()?,
                outlet: outlet.clone(),
                stop: Arc::clone(&sender.stop),
            };
            sender.audio = Some(spawn("disvoice-share-audio", move || worker.run())?);
        }
        let worker = VideoWorker {
            frames: prepared.frames,
            encoder: prepared.encoder,
            outlet: outlet.clone(),
            signals,
            cap: Arc::clone(&sender.cap),
            stop: Arc::clone(&sender.stop),
            blocked: Arc::clone(&sender.blocked),
            pacing: Pacing::new(prepared.quality.smoothness, cap),
            share: OutgoingShare::default(),
            gate: FrameGate::default(),
            target: None,
        };
        sender.video = Some(spawn("disvoice-share-video", move || worker.run())?);
        Ok(sender)
    }

    /// Nouveau plafond du serveur (`share_bitrate_changed`).
    pub(crate) fn set_cap(&self, cap: VideoBitrate) {
        self.cap.store(cap.kbps(), Ordering::Relaxed);
    }

    /// Fin de la source : passe à `true` quand elle s'arrête d'elle-même.
    pub(crate) fn ended(&self) -> watch::Receiver<bool> {
        self.ended.clone()
    }

    /// État du partage.
    pub(crate) fn state(&self) -> SendState {
        if self.blocked.load(Ordering::Relaxed) {
            SendState::TooLargeForCap
        } else {
            SendState::Sending
        }
    }

    /// Arrête la capture et les fils, et les attend sans bloquer la tâche
    /// appelante.
    pub(crate) async fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let sources = self.sources.take();
        let threads = [self.video.take(), self.audio.take()];
        let joined = tokio::task::spawn_blocking(move || {
            // Lâcher les sources arrête la capture du système.
            drop(sources);
            for thread in threads.into_iter().flatten() {
                let _ = thread.join();
            }
        })
        .await;
        if joined.is_err() {
            tracing::warn!("arrêt des fils du partage interrompu");
        }
    }
}

impl Drop for ShareSender {
    fn drop(&mut self) {
        // Les fils le voient au plus tard après `FRAME_WAIT` ou
        // `audio::AUDIO_POLL`, sans être attendus.
        self.stop.store(true, Ordering::Relaxed);
        // Lâcher une source arrête la capture du système, ce qui peut
        // prendre du temps : hors de l'appelant, souvent une tâche Tokio.
        if let Some(sources) = self.sources.take() {
            let released = std::thread::Builder::new()
                .name("disvoice-share-release".into())
                .spawn(move || drop(sources));
            if let Err(error) = released {
                tracing::warn!("sources du partage lâchées sur place : {error}");
            }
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
    /// Images clés trop grosses pour le plafond, même au plus bas.
    blocked: Arc<AtomicBool>,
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
            .set_connected(self.signals.ready.load(Ordering::Relaxed));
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
        if keyframe && !self.admit_keyframe(encoded.data().len(), now) {
            self.share.keyframe_lost();
            return;
        }
        if self.outlet.video(encoded) {
            self.share.sent(keyframe);
        } else {
            // La suite ne se décoderait pas sans cette image.
            self.share.keyframe_lost();
        }
    }

    /// Une image clé de `bytes` octets peut-elle partir ? Sinon le débit
    /// baisse, et au plus bas l'état du partage le dit.
    fn admit_keyframe(&mut self, bytes: usize, now: Instant) -> bool {
        let verdict = self.pacing.judge_keyframe(bytes, now);
        let unsendable = verdict == KeyframeVerdict::Unsendable;
        let was_blocked = self.blocked.swap(unsendable, Ordering::Relaxed);
        // Signalé une fois, au passage à l'état bloqué.
        if unsendable && !was_blocked {
            tracing::warn!("image clé de {bytes} octets : le partage ne passe pas sous le plafond");
        }
        match verdict {
            KeyframeVerdict::Send | KeyframeVerdict::SendAndSlowDown => true,
            KeyframeVerdict::Drop | KeyframeVerdict::Unsendable => {
                tracing::debug!(
                    "image clé de {bytes} octets, trop grosse pour le plafond : refaite"
                );
                false
            }
        }
    }
}
