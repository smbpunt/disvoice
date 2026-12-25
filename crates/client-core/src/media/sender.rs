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

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use disvoice_protocol::{VideoBitrate, VideoVersion, WantedVersions};
use tokio::sync::watch;

use super::pacing::split::desired_kbps;
use super::pacing::{Pacing, Smoothness};
use super::share::announced_audio;
use super::traits::{ScreenSource, ShareAudioSource};
use super::{LatestFrame, MediaError, VideoCodecs};
use crate::audio::codec::ShareAudioEncoder;
use crate::voice::screen_transport::{Bell, MediaOutlet};

mod audio;
mod cadence;
mod clock;
mod hub;
mod light;
mod prepared;
mod preview;
mod video;

use audio::AudioWorker;
use hub::{Hub, NewSound, Takeover};
use prepared::PreparedSound;
pub use prepared::{PreparedShare, SameSource, ShareInputs};
pub(crate) use preview::Feed;
use video::VideoWorker;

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

/// Capture of the current source. Dropping it stops the capture.
struct Sources {
    feed: Arc<Feed>,
    screen: Box<dyn ScreenSource>,
    audio: Option<Box<dyn ShareAudioSource>>,
}

/// An encoded version, as seen from the outside.
struct Version {
    version: VideoVersion,
    /// Its key frames are too big for the ceiling, even at the lowest.
    blocked: Arc<AtomicBool>,
}

/// Outgoing share in progress: source and encoding threads. Dropped without
/// [`Self::stop`] (or half built), it stops its threads anyway,
/// without waiting for them.
pub(crate) struct ShareSender {
    hub: Arc<Hub>,
    codecs: Arc<dyn VideoCodecs>,
    smoothness: Smoothness,
    cap: VideoBitrate,
    /// Versions someone receives, last list of the server.
    wanted: WantedVersions,
    /// Session the share goes to; `None` while it is lost.
    outlet: Option<MediaOutlet>,
    versions: [Version; 2],
    threads: Vec<JoinHandle<()>>,
    /// `None` once stopped.
    sources: Option<Sources>,
}

impl ShareSender {
    /// "Share": the source leaves its preview for the encoding threads, under
    /// the ceiling `cap`, for the versions `wanted`. Nothing goes out before
    /// [`Self::plug`]. If a thread does not start, those already launched stop.
    pub(crate) fn start(
        prepared: PreparedShare,
        cap: VideoBitrate,
        wanted: WantedVersions,
    ) -> Result<Self, MediaError> {
        Self::start_aged(prepared, cap, wanted, Duration::ZERO)
    }

    /// [`Self::start`], as if the share had been going on for `age`.
    fn start_aged(
        prepared: PreparedShare,
        cap: VideoBitrate,
        wanted: WantedVersions,
        age: Duration,
    ) -> Result<Self, MediaError> {
        if let Some((_, PreparedSound::Unchanged(_))) = prepared.capture {
            // Its sound was that of a share that is over.
            return Err(MediaError::Stopped);
        }
        let versions = [VideoVersion::Full, VideoVersion::Light].map(|version| Version {
            version,
            blocked: Arc::default(),
        });
        let mut sender = Self {
            hub: Arc::new(Hub::new(cap, age)),
            codecs: Arc::clone(&prepared.codecs),
            smoothness: prepared.quality.smoothness,
            cap,
            wanted,
            outlet: None,
            versions,
            threads: Vec::new(),
            sources: None,
        };
        sender.spawn_threads()?;
        sender.adopt(prepared);
        Ok(sender)
    }

    fn spawn_threads(&mut self) -> Result<(), MediaError> {
        for Version { version, blocked } in &self.versions {
            let worker = VideoWorker::new(
                *version,
                Arc::clone(&self.hub),
                Arc::clone(&self.codecs),
                Arc::clone(blocked),
                Pacing::new(*version, self.smoothness, self.cap),
            )?;
            let name = match version {
                VideoVersion::Full => "disvoice-share-video",
                VideoVersion::Light => "disvoice-share-light",
            };
            self.threads.push(spawn(name, move || worker.run())?);
        }
        let worker = AudioWorker::new(Arc::clone(&self.hub), ShareAudioEncoder::new()?);
        self.threads
            .push(spawn("disvoice-share-audio", move || worker.run())?);
        Ok(())
    }

    /// Shares another source, or the same one in another quality, instead of
    /// the current one (F456), whose images and sound stop at once and whose
    /// capture is then released. Same encoders, same tracks: nothing to do for
    /// the viewers. A source that stopped before the click changes nothing.
    pub(crate) fn replace(&mut self, prepared: PreparedShare) -> Result<(), MediaError> {
        if *prepared.ended().borrow() {
            return Err(MediaError::Stopped);
        }
        self.smoothness = prepared.quality.smoothness;
        self.adopt(prepared);
        Ok(())
    }

    /// Takes over a prepared source.
    fn adopt(&mut self, mut prepared: PreparedShare) {
        let Some((screen, sound)) = prepared.capture.take() else {
            return;
        };
        let feed = Arc::clone(&prepared.feed);
        let previous = self.sources.take();
        let (sound, audio, previous) = match (sound, previous) {
            (PreparedSound::Captured(source, queue), previous) => {
                (NewSound::Replaced(Some(queue)), Some(source), previous)
            }
            (PreparedSound::Silent, previous) => (NewSound::Replaced(None), None, previous),
            (PreparedSound::Unchanged(_), Some(mut previous)) => {
                let audio = previous.audio.take();
                (NewSound::Kept, audio, Some(previous))
            }
            (PreparedSound::Unchanged(_), None) => (NewSound::Kept, None, None),
        };
        feed.go_live(
            &self.hub,
            Takeover {
                sound,
                smoothness: self.smoothness,
            },
        );
        self.sources = Some(Sources {
            feed,
            screen,
            audio,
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
            audio: announced_audio(sources.audio.is_some()),
            codecs: Arc::clone(&self.codecs),
        })
    }

    /// Session the share goes to from now on: it starts again from a key
    /// frame there.
    pub(crate) fn plug(&mut self, outlet: MediaOutlet) {
        outlet.signals().want(&self.wanted);
        self.hub.plug(Some(outlet.clone()));
        self.outlet = Some(outlet);
    }

    /// The session is lost: the capture goes on, nothing is encoded (F476).
    pub(crate) fn unplug(&mut self) {
        self.hub.plug(None);
        self.outlet = None;
    }

    /// Rung by the session, to wake the encoding threads.
    pub(crate) fn bell(&self) -> &Arc<Bell> {
        self.hub.bell()
    }

    /// New server ceiling (`video_limits_changed`).
    pub(crate) fn set_cap(&mut self, cap: VideoBitrate) {
        self.cap = cap;
        self.hub.set_cap(cap);
    }

    /// Versions someone receives from now on (`video_versions_wanted`): what
    /// is no longer in the list stops being encoded and sent.
    pub(crate) fn want(&mut self, wanted: WantedVersions) {
        if let Some(outlet) = &self.outlet {
            outlet.signals().want(&wanted);
        }
        self.wanted = wanted;
    }

    /// Versions someone receives, as last told.
    pub(crate) fn wanted(&self) -> &WantedVersions {
        &self.wanted
    }

    /// Bitrate the link must carry for all that is wanted, in kbit/s.
    pub(crate) fn desired_kbps(&self) -> u32 {
        desired_kbps(self.smoothness, self.cap, &self.wanted)
    }

    /// Last image shared, as captured here, at the size sent (F459).
    pub(crate) fn shown(&self) -> LatestFrame {
        self.hub.shown()
    }

    /// End of the source: becomes `true` when it stops by itself.
    pub(crate) fn ended(&self) -> watch::Receiver<bool> {
        self.hub.ended()
    }

    /// State of the share. Nothing is too large while nobody receives it: no
    /// key frame is made to be judged again.
    pub(crate) fn state(&self) -> SendState {
        let blocked = self.versions.iter().any(|Version { version, blocked }| {
            self.wanted.as_slice().contains(version) && blocked.load(Ordering::Relaxed)
        });
        if blocked {
            SendState::TooLargeForCap
        } else {
            SendState::Sending
        }
    }

    /// Stops the capture and the threads, and waits for them without blocking the
    /// calling task.
    pub(crate) async fn stop(mut self) {
        self.hub.close();
        let sources = self.sources.take();
        let threads = std::mem::take(&mut self.threads);
        let joined = tokio::task::spawn_blocking(move || {
            // Dropping the sources stops the system capture.
            drop(sources);
            for thread in threads {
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
        // The threads see it at once, or after an image being encoded.
        self.hub.close();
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
        .name("disvoice-share-release".into())
        .spawn(move || drop(sources));
    if let Err(error) = released {
        tracing::warn!("share sources dropped in place: {error}");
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
