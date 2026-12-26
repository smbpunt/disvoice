//! Outgoing share (F117, F121, F122): a source captured in preview
//! ([`PreparedShare`]), then, from "Share" on, a hub every image goes through
//! ([`hub`]) and three dedicated threads, never a Tokio task, since encoding
//! blocks.
//!
//! - One picture thread per version ([`video`]): last image → encoder →
//!   `screen` session.
//! - Sound thread ([`audio`]): 48 kHz stereo from the source → 128 kbit/s
//!   stereo Opus → session.
//!
//! None encodes anything while nobody receives what it makes (F468). The source
//! and the quality change under them (F456), and so does the session, when it is
//! lost and opened again (F476).
//!
//! The webcam ([`webcam`]) goes the same way, without sound, from a camera
//! opened once for its preview and for the channel ([`camera`]).

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use disvoice_protocol::{VideoKind, VideoLimits, WantedVersions};

use super::MediaError;
use super::pacing::{ShareQuality, Terms};
use super::traits::{ScreenSource, ShareAudioSource};
use crate::audio::codec::ShareAudioEncoder;

mod audio;
mod cadence;
mod camera;
mod clock;
mod hub;
mod outgoing;
mod prepared;
mod preview;
mod reduce;
mod sound_switch;
mod video;
mod webcam;

use audio::AudioWorker;
pub use camera::{Cameras, OpenCamera, Retuned};
use hub::{NewSound, Takeover};
pub(crate) use outgoing::Outgoing;
pub use prepared::{PreparedShare, SameSource, ShareInputs};
use prepared::{PreparedSound, SameSound};
pub(crate) use preview::Feed;
pub(crate) use sound_switch::{SharedSound, SoundSwitch};
pub(crate) use webcam::WebcamSender;

/// State of an outgoing video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendState {
    /// The images go out (or will as soon as the session is established).
    Sending,
    /// The key frames stay bigger than one second of the server's
    /// ceiling, even at the lowest bitrate: the server would not relay them,
    /// the video cannot go out at this ceiling (F125).
    TooLargeForCap,
}

/// Capture of the current source. Dropping it stops the capture.
struct Sources {
    feed: Arc<Feed>,
    screen: Box<dyn ScreenSource>,
    sound: SourceSound,
}

/// Sound of the current source.
enum SourceSound {
    /// The system does not capture it.
    None,
    /// It is captured as long as its source lives.
    Captured(Box<dyn ShareAudioSource>),
    /// Left out by the user: the source, not started, to put it back.
    LeftOut(Box<dyn ShareAudioSource>),
}

impl SourceSound {
    fn same(&self) -> SameSound {
        match self {
            Self::None => SameSound::None,
            Self::Captured(source) => SameSound::Captured(source.again()),
            Self::LeftOut(source) => SameSound::LeftOut(source.again()),
        }
    }
}

/// Outgoing share in progress: source and encoding threads. Dropped without
/// [`Self::stop`] (or half built), it stops its threads anyway,
/// without waiting for them.
pub(crate) struct ShareSender {
    pub(crate) video: Outgoing,
    limits: VideoLimits,
    /// Quality chosen: the limits of the server may lower what goes out.
    quality: ShareQuality,
    /// `None` once stopped.
    sources: Option<Sources>,
}

impl ShareSender {
    /// "Share": the source leaves its preview for the encoding threads, under
    /// the limits of the server, for the versions `wanted`. Nothing goes out
    /// before [`Outgoing::plug`].
    pub(crate) fn start(
        prepared: PreparedShare,
        limits: VideoLimits,
        wanted: WantedVersions,
    ) -> Result<Self, MediaError> {
        Self::start_aged(prepared, limits, wanted, Duration::ZERO)
    }

    /// [`Self::start`], as if the share had been going on for `age`.
    fn start_aged(
        prepared: PreparedShare,
        limits: VideoLimits,
        wanted: WantedVersions,
        age: Duration,
    ) -> Result<Self, MediaError> {
        if let Some((_, PreparedSound::Unchanged(_))) = prepared.capture {
            // Its sound was that of a share that is over.
            return Err(MediaError::Stopped);
        }
        let quality = prepared.quality;
        let codecs = Arc::clone(&prepared.codecs);
        let terms = Terms::share(quality, &limits);
        let mut video = Outgoing::start(VideoKind::Share, codecs, terms, wanted, age)?;
        let worker = AudioWorker::new(
            Arc::clone(&video.hub),
            ShareAudioEncoder::new()?,
            prepared.switch.clone(),
        );
        video.add_thread(spawn("disvoice-share-audio", move || worker.run())?);
        let mut sender = Self {
            video,
            limits,
            quality,
            sources: None,
        };
        sender.adopt(prepared);
        Ok(sender)
    }

    /// Shares another source, or the same one in another quality, instead of
    /// the current one (F456), whose images and sound stop at once and whose
    /// capture is then released. Same encoders, same tracks: nothing to do for
    /// the viewers. A source that stopped before the click changes nothing.
    pub(crate) fn replace(&mut self, prepared: PreparedShare) -> Result<(), MediaError> {
        if prepared.ended().borrow().is_some() {
            return Err(MediaError::Stopped);
        }
        self.adopt(prepared);
        Ok(())
    }

    /// Takes over a prepared source.
    fn adopt(&mut self, mut prepared: PreparedShare) {
        let Some((screen, sound)) = prepared.capture.take() else {
            return;
        };
        self.quality = prepared.quality;
        let feed = Arc::clone(&prepared.feed);
        let mut previous = self.sources.take();
        let (new, sound) = match sound {
            PreparedSound::Captured(source, queue) => {
                let captured = SourceSound::Captured(source);
                (NewSound::Replaced(Some(queue)), captured)
            }
            PreparedSound::Silent => (NewSound::Replaced(None), SourceSound::None),
            PreparedSound::LeftOut(source) => {
                (NewSound::Replaced(None), SourceSound::LeftOut(source))
            }
            PreparedSound::Unchanged(_) => {
                let previous = previous.as_mut().map(|previous| &mut previous.sound);
                let kept = previous.map(|sound| std::mem::replace(sound, SourceSound::None));
                (NewSound::Kept, kept.unwrap_or(SourceSound::None))
            }
        };
        let terms = Terms::share(self.quality, &self.limits);
        self.video.expect_terms(terms);
        feed.go_live(&self.video.hub, Takeover { sound: new, terms });
        self.sources = Some(Sources {
            feed,
            screen,
            sound,
        });
        if let Some(previous) = previous {
            previous.feed.close();
            release(previous);
        }
    }

    /// The source in progress, to prepare it again in another quality.
    pub(crate) fn same_source(&self) -> Option<SameSource> {
        let sources = self.sources.as_ref()?;
        Some(SameSource {
            screen: sources.screen.again(),
            sound: sources.sound.same(),
            codecs: Arc::clone(&self.video.codecs),
        })
    }

    /// New limits of the server (`video_limits_changed`), applied from the
    /// next image on.
    pub(crate) fn set_limits(&mut self, limits: VideoLimits) {
        self.limits = limits;
        self.video.set_terms(Terms::share(self.quality, &limits));
    }

    /// Stops the capture and the threads, and waits for them without blocking the
    /// calling task.
    pub(crate) async fn stop(mut self) {
        let sources = self.sources.take();
        self.video.finish(sources).await;
    }
}

impl Drop for ShareSender {
    fn drop(&mut self) {
        if let Some(sources) = self.sources.take() {
            sources.feed.close();
            release(sources);
        }
    }
}

/// Stops the capture of a source that is no longer wanted, which can take
/// time: off the caller, often a Tokio task.
fn release(sources: impl Send + 'static) {
    let released = std::thread::Builder::new()
        .name("disvoice-capture-release".into())
        .spawn(move || drop(sources));
    if let Err(error) = released {
        tracing::warn!("capture dropped in place: {error}");
    }
}

fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> Result<JoinHandle<()>, MediaError> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(body)
        .map_err(|error| MediaError::Unavailable(error.to_string()))
}

#[cfg(test)]
mod tests;
