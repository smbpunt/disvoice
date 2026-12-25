//! Encoding thread of one version of the outgoing share picture: last image of
//! the [`Hub`] → rhythm ([`Cadence`]) → size of the version → encoder set by
//! [`Pacing`] → hub → session. The encoder is opened when someone receives the
//! version, and closed when nobody does any more (F468). A key frame is forced
//! when the version starts to go out, with another source, on the server's
//! request, and after any encoded image that did not go out (the rest would not
//! decode).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use disvoice_protocol::VideoVersion;

use super::cadence::{Cadence, Due, Output};
use super::hub::{Captured, Fate, Glance, Hub, SourceNumber};
use super::light::Reducer;
use crate::media::pacing::{EncoderTarget, KeyframeVerdict, Pacing, split};
use crate::media::share::{FramePlan, OutgoingShare};
use crate::media::{EncodedFrame, FrameKind, MediaError, VideoCodecs, VideoEncoder};
use crate::voice::screen_transport::MediaOutlet;

/// Age beyond which an image leaves with the instant of its encoding rather
/// than of its capture: a window still for ten minutes would otherwise start
/// ten minutes in the past.
const FRESH: Duration = Duration::from_millis(500);

/// What the thread was last told of: another source or another session starts
/// the stream again.
#[derive(Default)]
struct Following {
    source: SourceNumber,
    link: Option<Arc<MediaOutlet>>,
}

/// Encoding thread of a version.
pub(super) struct VideoWorker {
    version: VideoVersion,
    hub: Arc<Hub>,
    codecs: Arc<dyn VideoCodecs>,
    /// Key frames of this version too big for the ceiling, even at the lowest.
    blocked: Arc<AtomicBool>,
    encoder: Option<Box<dyn VideoEncoder>>,
    target: Option<EncoderTarget>,
    /// Present for the light version.
    reducer: Option<Reducer>,
    pacing: Pacing,
    share: OutgoingShare,
    cadence: Cadence,
    following: Following,
    /// Instant of the last image given to an encoder.
    last: Duration,
}

/// An image to encode, and how.
struct Task {
    image: Captured,
    source: SourceNumber,
    link: Arc<MediaOutlet>,
    target: EncoderTarget,
    keyframe: bool,
    again: bool,
    now: Duration,
}

impl VideoWorker {
    pub(super) fn new(
        version: VideoVersion,
        hub: Arc<Hub>,
        codecs: Arc<dyn VideoCodecs>,
        blocked: Arc<AtomicBool>,
        pacing: Pacing,
    ) -> Result<Self, MediaError> {
        let reducer = match version {
            VideoVersion::Full => None,
            VideoVersion::Light => Some(Reducer::new()?),
        };
        Ok(Self {
            version,
            hub,
            codecs,
            blocked,
            encoder: None,
            target: None,
            reducer,
            pacing,
            share: OutgoingShare::default(),
            cadence: Cadence::default(),
            following: Following::default(),
            last: Duration::ZERO,
        })
    }

    pub(super) fn run(mut self) {
        let hub = Arc::clone(&self.hub);
        loop {
            // Read before the look: what changes during it is not missed.
            let seen = hub.bell().rings();
            let Some(glance) = hub.glance() else {
                break;
            };
            let next = self.step(glance);
            let limit = next.map(|next| next.saturating_sub(hub.now()));
            hub.bell().wait(seen, limit);
        }
    }

    /// Encodes what is due; returns when to look again, if nothing changes
    /// until then.
    fn step(&mut self, glance: Glance) -> Option<Duration> {
        self.follow(&glance);
        let FramePlan::Encode { keyframe } = self.share.plan() else {
            return None;
        };
        let (image, link) = glance.image.zip(glance.link)?;
        let target = self.pacing.target(Instant::now());
        let due = self
            .cadence
            .due(image.number, keyframe, target.frame_rate, glance.now);
        match due {
            Due::At(at) => Some(at),
            Due::Now { keyframe, again } => {
                self.encode(Task {
                    image,
                    source: glance.source,
                    link,
                    target,
                    keyframe,
                    again,
                    now: glance.now,
                });
                Some(glance.now)
            }
        }
    }

    /// Takes in what the session, the server and the user have changed.
    fn follow(&mut self, glance: &Glance) {
        let same_link = match (&self.following.link, &glance.link) {
            (Some(before), Some(now)) => Arc::ptr_eq(before, now),
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        if self.following.source != glance.source || !same_link {
            self.following = Following {
                source: glance.source,
                link: glance.link.clone(),
            };
            self.share.restart();
            self.cadence.restart();
        }
        let Some(link) = &glance.link else {
            self.share.set_open(false);
            return;
        };
        let signals = link.signals();
        let version = signals.version(self.version);
        if !version.is_wanted() {
            // The system only has a few hardware encoders.
            self.encoder = None;
        }
        self.share.set_open(version.is_open());
        if version.take_keyframe() {
            self.share.keyframe_requested();
        }
        self.pacing
            .follow(glance.rules.smoothness, glance.rules.cap);
        let light = signals.version(VideoVersion::Light).is_wanted();
        let room = signals
            .estimate_kbps()
            .map(|estimate| split::room(self.version, estimate, light));
        self.pacing.set_room(room);
    }

    fn encode(&mut self, task: Task) {
        let encoded = match self.produce(&task) {
            Ok(encoded) => encoded,
            Err(error) => {
                tracing::warn!("encoding an image ({:?}): {error}", self.version);
                // Possibly out of use: the next one starts from scratch.
                self.encoder = None;
                self.share.lost();
                self.cadence.failed(task.now);
                return;
            }
        };
        let output = match &encoded {
            Some((encoded, at)) if encoded.timestamp() >= *at => Output::Prompt,
            Some(_) | None => Output::Late,
        };
        let number = task.image.number;
        self.cadence
            .encoded(number, task.keyframe, output, task.now);
        if let Some((encoded, _)) = encoded {
            self.send(encoded, &task);
        }
    }

    /// Encodes the image of `task`; returns what the encoder gives, with the
    /// instant of that image. `None` as well if the source has changed.
    fn produce(&mut self, task: &Task) -> Result<Option<(EncodedFrame, Duration)>, MediaError> {
        let mut frame = task.image.frame.clone();
        let old = task.now.saturating_sub(frame.timestamp()) > FRESH;
        // Captured while the previous image was being repeated: dated before
        // that repeat, it would take the stream back.
        let overtaken = frame.timestamp() <= self.last;
        if task.again || old || overtaken {
            match self.hub.date_again(task.source, frame, task.now) {
                Some(dated) => frame = dated,
                None => return Ok(None),
            }
        }
        if let Some(reducer) = &mut self.reducer {
            frame = reducer.reduce(frame)?;
        }
        let at = frame.timestamp();
        self.last = at;
        let kind = if task.keyframe {
            FrameKind::Key
        } else {
            FrameKind::Delta
        };
        let encoder = self.encoder(task.target)?;
        let encoded = encoder.encode(&frame, kind)?;
        Ok(encoded.map(|encoded| (encoded, at)))
    }

    /// Encoder of the version, opened if needed and set to `target`.
    fn encoder(&mut self, target: EncoderTarget) -> Result<&mut Box<dyn VideoEncoder>, MediaError> {
        let encoder = match self.encoder.take() {
            Some(encoder) => encoder,
            None => {
                self.target = None;
                self.codecs.encoder()?
            }
        };
        let encoder = self.encoder.insert(encoder);
        if self.target != Some(target) {
            match encoder.set_target(target) {
                Ok(()) => self.target = Some(target),
                Err(error) => tracing::warn!("encoder setting: {error}"),
            }
        }
        Ok(encoder)
    }

    fn send(&mut self, encoded: EncodedFrame, task: &Task) {
        let keyframe = encoded.is_keyframe();
        if keyframe {
            self.cadence.keyframe_out();
            if !self.admit_keyframe(encoded.data().len(), task.now) {
                self.share.lost();
                return;
            }
        }
        if !self.share.admits(keyframe) {
            return;
        }
        match self.hub.send(self.version, encoded, &task.link) {
            Fate::Sent => self.share.sent(keyframe),
            // The next look starts the stream of the new source.
            Fate::Stale => {}
            Fate::Lost => self.share.lost(),
        }
    }

    /// Can a key frame of `bytes` bytes go out? Otherwise the bitrate
    /// drops, and at the lowest the share state says so.
    fn admit_keyframe(&mut self, bytes: usize, now: Duration) -> bool {
        let verdict = self.pacing.judge_keyframe(bytes, Instant::now());
        let unsendable = verdict == KeyframeVerdict::Unsendable;
        let was_blocked = self.blocked.swap(unsendable, Ordering::Relaxed);
        if unsendable {
            self.cadence.refused(now);
            // Signalled once, on switching to the blocked state.
            if !was_blocked {
                tracing::warn!("key frame of {bytes} bytes: does not fit under the ceiling");
            }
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

#[cfg(test)]
mod tests;
