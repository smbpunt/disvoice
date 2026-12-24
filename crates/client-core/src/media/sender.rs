//! Outgoing share (F117, F121, F122): capture started before the announcement, then
//! two dedicated threads, never a Tokio task, since encoding blocks.
//!
//! - Video thread ([`video`]): captured image → encoder → `screen` session.
//! - Sound thread ([`audio`]): 48 kHz stereo from the source → 128 kbit/s
//!   stereo Opus → session.
//!
//! Neither encodes anything while nobody receives the share (F468).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;

use disvoice_protocol::{ShareAudio, ShareSource, VideoBitrate, WantedVersions};
use tokio::sync::watch;

use super::MediaError;
use super::pacing::{Pacing, ShareQuality, Smoothness, desired_kbps};
use super::share::announced_audio;
use super::traits::{
    AudioQueue, CaptureRequest, FrameQueue, ScreenSource, ShareAudioSource, VideoEncoder,
    audio_queue, frame_queue,
};
use crate::audio::codec::ShareAudioEncoder;
use crate::voice::screen_transport::MediaOutlet;

mod audio;
mod video;

use audio::AudioWorker;
use video::{VideoLinks, VideoWorker};

/// What is needed to share, provided by the system implementation
/// (`crates/platform`) or by the test fakes.
pub struct ShareInputs {
    /// Screen or window chosen.
    pub screen: Box<dyn ScreenSource>,
    /// Share sound; `None` if the system cannot capture it
    /// (F122).
    pub audio: Option<Box<dyn ShareAudioSource>>,
    /// H.264 encoder.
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
    outlet: MediaOutlet,
    smoothness: Smoothness,
    cap: VideoBitrate,
    /// Ceiling, as read by the video thread, in kbit/s.
    cap_kbps: Arc<AtomicU32>,
    /// Versions someone receives, last list of the server.
    wanted: WantedVersions,
    blocked: Arc<AtomicBool>,
    video: Option<JoinHandle<()>>,
    audio: Option<JoinHandle<()>>,
    /// Kept alive: dropping them stops the capture.
    sources: Option<Sources>,
    /// End of the source signalled by itself ([`super::FrameSink::end`]).
    ended: watch::Receiver<bool>,
}

impl ShareSender {
    /// Launches the encoding threads towards `outlet`, under the ceiling `cap`,
    /// for the versions `wanted`. If a thread does not start, those already
    /// launched stop.
    pub(crate) fn start(
        prepared: PreparedShare,
        outlet: MediaOutlet,
        cap: VideoBitrate,
        wanted: WantedVersions,
    ) -> Result<Self, MediaError> {
        let (audio_source, audio_queue) = match prepared.audio {
            Some((source, queue)) => (Some(source), Some(queue)),
            None => (None, None),
        };
        let mut sender = Self {
            ended: prepared.frames.ended.clone(),
            stop: Arc::new(AtomicBool::new(false)),
            smoothness: prepared.quality.smoothness,
            cap,
            cap_kbps: Arc::new(AtomicU32::new(cap.kbps())),
            wanted,
            blocked: Arc::new(AtomicBool::new(false)),
            video: None,
            audio: None,
            sources: Some((prepared.screen, audio_source)),
            outlet,
        };
        sender.outlet.signals().want(&sender.wanted);
        if let Some(queue) = audio_queue {
            let worker = AudioWorker {
                queue,
                encoder: ShareAudioEncoder::new()?,
                outlet: sender.outlet.clone(),
                stop: Arc::clone(&sender.stop),
            };
            sender.audio = Some(spawn("disvoice-share-audio", move || worker.run())?);
        }
        let links = VideoLinks {
            outlet: sender.outlet.clone(),
            cap_kbps: Arc::clone(&sender.cap_kbps),
            stop: Arc::clone(&sender.stop),
            blocked: Arc::clone(&sender.blocked),
        };
        let worker = VideoWorker::new(prepared.frames, prepared.encoder, links, sender.pacing());
        sender.video = Some(spawn("disvoice-share-video", move || worker.run())?);
        Ok(sender)
    }

    /// New server ceiling (`video_limits_changed`).
    pub(crate) fn set_cap(&mut self, cap: VideoBitrate) {
        self.cap = cap;
        self.cap_kbps.store(cap.kbps(), Ordering::Relaxed);
    }

    /// Versions someone receives from now on (`video_versions_wanted`): what
    /// is no longer in the list stops being encoded and sent.
    pub(crate) fn want(&mut self, wanted: WantedVersions) {
        self.outlet.signals().want(&wanted);
        self.wanted = wanted;
    }

    /// Bitrate the link must carry for all that is wanted, in kbit/s.
    pub(crate) fn desired_kbps(&self) -> u32 {
        desired_kbps(self.smoothness, self.cap, &self.wanted)
    }

    fn pacing(&self) -> Pacing {
        Pacing::new(self.smoothness, self.cap)
    }

    /// End of the source: becomes `true` when it stops by itself.
    pub(crate) fn ended(&self) -> watch::Receiver<bool> {
        self.ended.clone()
    }

    /// State of the share. Nothing is too large while nobody receives it: no
    /// key frame is made to be judged again.
    pub(crate) fn state(&self) -> SendState {
        let version = self.outlet.signals().version(video::VERSION);
        if version.is_wanted() && self.blocked.load(Ordering::Relaxed) {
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
        // The threads see it after `video::FRAME_WAIT` or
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
