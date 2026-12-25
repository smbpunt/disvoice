//! Source opened and captured, not shared yet: it only feeds its preview
//! ([`super::preview`]) until "Share".

use std::sync::Arc;

use disvoice_protocol::{ShareAudio, ShareSource};
use tokio::sync::watch;

use super::preview::Feed;
use super::release;
use crate::media::pacing::ShareQuality;
use crate::media::share::announced_audio;
use crate::media::traits::{
    AudioQueue, CaptureRequest, ScreenSource, ShareAudioSource, audio_queue, frame_feed,
};
use crate::media::{LatestFrame, MediaError, VideoCodecs};

/// What is needed to share, provided by the system implementation
/// (`crates/platform`) or by the test fakes.
pub struct ShareInputs {
    /// Screen or window chosen.
    pub screen: Box<dyn ScreenSource>,
    /// Share sound; `None` if the system cannot capture it
    /// (F122).
    pub audio: Option<Box<dyn ShareAudioSource>>,
    /// Where the encoders come from: each version opens its own when someone
    /// receives it (F468).
    pub codecs: Arc<dyn VideoCodecs>,
    /// Quality chosen (F121).
    pub quality: ShareQuality,
}

/// The source of a share in progress, to capture it again in another quality
/// ([`PreparedShare::start_again`]).
pub struct SameSource {
    pub(super) screen: Box<dyn ScreenSource>,
    pub(super) audio: ShareAudio,
    pub(super) codecs: Arc<dyn VideoCodecs>,
}

/// Sound of a source that has started.
pub(super) enum PreparedSound {
    /// Captured, with its source to keep alive.
    Captured(Box<dyn ShareAudioSource>, AudioQueue),
    /// None: the system cannot capture it.
    Silent,
    /// That of the share in progress, whose quality alone changes.
    Unchanged(ShareAudio),
}

/// Capture started, seen in its preview alone: enough to announce the
/// share (`start_share`, `update_share`) with the sound actually captured.
/// Nothing of it is encoded nor sent before "Share" (F486). Dropped, it
/// stops its capture.
pub struct PreparedShare {
    pub(super) kind: ShareSource,
    pub(super) quality: ShareQuality,
    pub(super) codecs: Arc<dyn VideoCodecs>,
    pub(super) feed: Arc<Feed>,
    /// `None` once handed over to the share.
    pub(super) capture: Option<(Box<dyn ScreenSource>, PreparedSound)>,
    audio: ShareAudio,
}

impl PreparedShare {
    /// Starts the image and sound capture, outside Tokio tasks (the
    /// system may take its time). If the sound does not start, the
    /// share goes out without sound.
    pub async fn start(inputs: ShareInputs) -> Result<Self, MediaError> {
        blocking(move || {
            let ShareInputs {
                screen,
                audio,
                codecs,
                quality,
            } = inputs;
            Self::start_blocking(screen, codecs, quality, || {
                audio.map_or(PreparedSound::Silent, start_sound)
            })
        })
        .await
    }

    /// Captures the source of the share in progress in another quality, next
    /// to the capture that goes out, to replace it at "Share" (F456). Its
    /// sound does not change: without that share, there is nothing to replace
    /// and it cannot start another.
    pub async fn start_again(
        source: SameSource,
        quality: ShareQuality,
    ) -> Result<Self, MediaError> {
        blocking(move || {
            let SameSource {
                screen,
                audio,
                codecs,
            } = source;
            Self::start_blocking(screen, codecs, quality, || PreparedSound::Unchanged(audio))
        })
        .await
    }

    fn start_blocking(
        mut screen: Box<dyn ScreenSource>,
        codecs: Arc<dyn VideoCodecs>,
        quality: ShareQuality,
        sound: impl FnOnce() -> PreparedSound,
    ) -> Result<Self, MediaError> {
        let (sink, feed) = frame_feed();
        let request = CaptureRequest {
            max_size: quality.definition.max_size(),
            frame_rate: quality.smoothness.frame_rate(),
        };
        screen.start(request, sink)?;
        let sound = sound();
        let audio = match &sound {
            PreparedSound::Captured(..) => announced_audio(true),
            PreparedSound::Silent => announced_audio(false),
            PreparedSound::Unchanged(audio) => *audio,
        };
        Ok(Self {
            kind: screen.kind(),
            quality,
            codecs,
            feed,
            capture: Some((screen, sound)),
            audio,
        })
    }

    /// The source seen in this preview, to capture it again in another
    /// quality, its sound left out ([`Self::take_sound`]). `None` once handed
    /// over.
    pub(crate) fn same_source(&self) -> Option<SameSource> {
        let (screen, _) = self.capture.as_ref()?;
        Some(SameSource {
            screen: screen.again(),
            audio: self.audio,
            codecs: Arc::clone(&self.codecs),
        })
    }

    /// Takes over the sound of the capture this one replaces, which goes on
    /// without a cut: same source, another quality.
    pub(crate) fn take_sound(&mut self, previous: &mut Self) {
        if let (Some((_, sound @ PreparedSound::Unchanged(_))), Some((_, kept))) =
            (&mut self.capture, &mut previous.capture)
        {
            *sound = std::mem::replace(kept, PreparedSound::Silent);
        }
    }

    /// Leaves the sound out of the share (F454): its capture stops.
    pub(crate) fn mute(&mut self) {
        self.audio = announced_audio(false);
        if let Some((_, sound)) = &mut self.capture {
            release(std::mem::replace(sound, PreparedSound::Silent));
        }
    }

    /// Screen or window, to announce through `start_share`.
    pub fn source(&self) -> ShareSource {
        self.kind
    }

    /// With or without sound, to announce through `start_share` (F122).
    pub fn audio(&self) -> ShareAudio {
        self.audio
    }

    /// Last captured image, at the size that would be sent: the preview of
    /// the launcher, until "Share" (F456).
    pub fn preview(&self) -> LatestFrame {
        self.feed.preview()
    }

    /// Becomes `true` if the source stops by itself in the meantime (window
    /// closed, screen unplugged).
    pub fn ended(&self) -> watch::Receiver<bool> {
        self.feed.ended()
    }
}

impl Drop for PreparedShare {
    fn drop(&mut self) {
        // Given up: the source has nobody to capture for any more.
        if let Some(capture) = self.capture.take() {
            self.feed.close();
            release(capture);
        }
    }
}

fn start_sound(mut source: Box<dyn ShareAudioSource>) -> PreparedSound {
    let (sink, queue) = audio_queue();
    match source.start(sink) {
        Ok(()) => PreparedSound::Captured(source, queue),
        Err(error) => {
            tracing::warn!("share without sound: {error}");
            PreparedSound::Silent
        }
    }
}

async fn blocking(
    start: impl FnOnce() -> Result<PreparedShare, MediaError> + Send + 'static,
) -> Result<PreparedShare, MediaError> {
    tokio::task::spawn_blocking(start)
        .await
        .map_err(|_| MediaError::Stopped)?
}

impl std::fmt::Debug for PreparedShare {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PreparedShare")
            .field("kind", &self.kind)
            .field("quality", &self.quality)
            .field("audio", &self.audio)
            .finish_non_exhaustive()
    }
}
