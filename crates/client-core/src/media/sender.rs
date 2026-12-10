//! Outgoing share (F117, F121, F122): capture started before the announcement, then
//! two dedicated threads, never a Tokio task, since encoding blocks.
//!
//! - Video thread: captured image → pacing ([`FrameGate`]) → encoder set
//!   by [`Pacing`] → `screen` session. A key frame is forced at
//!   session opening, on the server's request, and after any encoded
//!   image that did not go out (the rest would not decode).
//! - Sound thread: 48 kHz stereo from the source → 128 kbit/s stereo Opus →
//!   session. Neither echo cancellation nor noise reduction.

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

/// Maximum wait for an image before rechecking the stop.
const FRAME_WAIT: Duration = Duration::from_millis(100);

/// What is needed to share, provided by the system implementation
/// (`crates/platform`) or by the test fakes.
pub struct ShareInputs {
    /// Screen or window chosen.
    pub screen: Box<dyn ScreenSource>,
    /// Share sound; `None` if the system cannot capture it
    /// (F122).
    pub audio: Option<Box<dyn ShareAudioSource>>,
    /// Encodeur H.264.
    pub encoder: Box<dyn VideoEncoder>,
    /// Quality chosen (F121).
    pub quality: ShareQuality,
}

/// Capture started, not yet linked to the session: enough to announce the
/// share (`start_share`) with the sound actually captured.
pub struct PreparedShare {
    kind: ShareSource,
    quality: ShareQuality,
    screen: Box<dyn ScreenSource>,
    audio: Option<(Box<dyn ShareAudioSource>, AudioQueue)>,
    frames: FrameQueue,
    encoder: Box<dyn VideoEncoder>,
}

impl PreparedShare {
    /// Starts the image and sound capture, outside Tokio tasks (the
    /// system may take its time). If the sound does not start, the
    /// share goes out without sound.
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
                    tracing::warn!("share without sound: {error}");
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

    /// Screen or window, to announce through `start_share`.
    pub fn source(&self) -> ShareSource {
        self.kind
    }

    /// With or without sound, to announce through `start_share` (F122).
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

/// State of an outgoing share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendState {
    /// The images go out (or will as soon as the session is established).
    Sending,
    /// The key frames stay bigger than one second of the server's
    /// ceiling, even at the lowest bitrate: the server would not relay them,
    /// the share cannot go out at this ceiling (F125).
    TooLargeForCap,
}

/// Sources of a share: the image, and the sound if it started.
type Sources = (Box<dyn ScreenSource>, Option<Box<dyn ShareAudioSource>>);

/// Outgoing share in progress: sources and encoding threads. Dropped without
/// [`Self::stop`] (or half built), it stops its threads anyway,
/// without waiting for them.
pub(crate) struct ShareSender {
    stop: Arc<AtomicBool>,
    cap: Arc<AtomicU32>,
    blocked: Arc<AtomicBool>,
    video: Option<JoinHandle<()>>,
    audio: Option<JoinHandle<()>>,
    /// Kept alive: dropping them stops the capture.
    sources: Option<Sources>,
    /// End of the source signalled by itself ([`super::FrameSink::end`]).
    ended: watch::Receiver<bool>,
}

impl ShareSender {
    /// Launches the encoding threads towards `outlet`, under the ceiling `cap`;
    /// `signals` comes from the session. If a thread does not start, those already
    /// launched stop.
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

    /// New server ceiling (`share_bitrate_changed`).
    pub(crate) fn set_cap(&self, cap: VideoBitrate) {
        self.cap.store(cap.kbps(), Ordering::Relaxed);
    }

    /// End of the source: becomes `true` when it stops by itself.
    pub(crate) fn ended(&self) -> watch::Receiver<bool> {
        self.ended.clone()
    }

    /// State of the share.
    pub(crate) fn state(&self) -> SendState {
        if self.blocked.load(Ordering::Relaxed) {
            SendState::TooLargeForCap
        } else {
            SendState::Sending
        }
    }

    /// Stops the capture and the threads, and waits for them without blocking the
    /// calling task.
    pub(crate) async fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let sources = self.sources.take();
        let threads = [self.video.take(), self.audio.take()];
        let joined = tokio::task::spawn_blocking(move || {
            // Dropping the sources stops the system capture.
            drop(sources);
            for thread in threads.into_iter().flatten() {
                let _ = thread.join();
            }
        })
        .await;
        if joined.is_err() {
            tracing::warn!("stopping the share threads interrupted");
        }
    }
}

impl Drop for ShareSender {
    fn drop(&mut self) {
        // The threads see it after `FRAME_WAIT` or
        // `audio::AUDIO_POLL` at the latest, without being waited for.
        self.stop.store(true, Ordering::Relaxed);
        // Dropping a source stops the system capture, which can
        // take time: off the caller, often a Tokio task.
        if let Some(sources) = self.sources.take() {
            let released = std::thread::Builder::new()
                .name("disvoice-share-release".into())
                .spawn(move || drop(sources));
            if let Err(error) = released {
                tracing::warn!("share sources dropped in place: {error}");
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

/// Video thread: capture → encoder → session.
struct VideoWorker {
    frames: FrameQueue,
    encoder: Box<dyn VideoEncoder>,
    outlet: ScreenOutlet,
    signals: Arc<SenderSignals>,
    cap: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    /// Key frames too big for the ceiling, even at the lowest.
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
        tracing::debug!("share stopped; {dropped} images lost before the encoder");
    }

    /// Reads the session signals and sets the encoder.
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
                Err(error) => tracing::warn!("encoder setting: {error}"),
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
                tracing::warn!("encoding an image: {error}");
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
            // The rest would not decode without this image.
            self.share.keyframe_lost();
        }
    }

    /// Can a key frame of `bytes` bytes go out? Otherwise the bitrate
    /// drops, and at the lowest the share state says so.
    fn admit_keyframe(&mut self, bytes: usize, now: Instant) -> bool {
        let verdict = self.pacing.judge_keyframe(bytes, now);
        let unsendable = verdict == KeyframeVerdict::Unsendable;
        let was_blocked = self.blocked.swap(unsendable, Ordering::Relaxed);
        // Signalled once, on switching to the blocked state.
        if unsendable && !was_blocked {
            tracing::warn!("key frame of {bytes} bytes: the share does not fit under the ceiling");
        }
        match verdict {
            KeyframeVerdict::Send | KeyframeVerdict::SendAndSlowDown => true,
            KeyframeVerdict::Drop | KeyframeVerdict::Unsendable => {
                tracing::debug!("key frame of {bytes} bytes, too big for the ceiling: redone");
                false
            }
        }
    }
}
