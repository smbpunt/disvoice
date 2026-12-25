//! Hub of an outgoing video: the one place every captured image goes through
//! on its way to the encoders, and every encoded one on its way to the session.
//! It keeps the last image, which each version encodes at its own pace or
//! again on demand, dates the images on one clock that never goes back, and
//! numbers the sources: an image, a sound or an encoder output of a past source
//! is thrown away here (F456, F486).
//!
//! Every decision is taken under one lock, down to the queue of the session:
//! once an image of a new source has gone out, none of the old one can follow,
//! on either version.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use disvoice_protocol::{VideoBitrate, VideoVersion};
use tokio::sync::watch;

use super::clock::StreamClock;
use crate::media::pacing::Smoothness;
use crate::media::traits::{AudioQueue, Delivery};
use crate::media::{EncodedFrame, LatestFrame, VideoFrame};
use crate::voice::OutgoingFrame;
use crate::voice::screen_transport::{Bell, MediaOutlet};

/// Number of a source, in the order they were shared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct SourceNumber(u32);

/// Number of a sound: a new quality keeps the sound of its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct SoundNumber(u32);

/// Sound that comes with a source.
pub(crate) enum NewSound {
    /// The one captured with it, or none.
    Replaced(Option<AudioQueue>),
    /// The same as before: only the quality changes.
    Kept,
}

/// What changes with a source.
pub(crate) struct Takeover {
    pub(crate) sound: NewSound,
    pub(crate) smoothness: Smoothness,
}

/// What the session and the server impose on both versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rules {
    pub(super) cap: VideoBitrate,
    pub(super) smoothness: Smoothness,
}

/// Last captured image, dated by the common clock.
#[derive(Debug, Clone)]
pub(super) struct Captured {
    /// Position among all the images captured.
    pub(super) number: u64,
    pub(super) frame: VideoFrame,
}

/// What an encoding thread needs to decide, at one instant.
pub(super) struct Glance {
    pub(super) now: Duration,
    pub(super) source: SourceNumber,
    pub(super) image: Option<Captured>,
    pub(super) rules: Rules,
    /// Session to send to; `None` while it is lost (F476).
    pub(super) link: Option<Arc<MediaOutlet>>,
}

/// Fate of an encoded image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fate {
    /// On its way to the session.
    Sent,
    /// It comes from a source that is no longer shared: thrown away.
    Stale,
    /// The session is lost, or its queue is full.
    Lost,
}

struct State {
    clock: StreamClock,
    source: SourceNumber,
    /// Instant from which the images are of the current source.
    since: Duration,
    image: Option<Captured>,
    /// Images captured so far, all sources together.
    captured: u64,
    rules: Rules,
    link: Option<Arc<MediaOutlet>>,
    sound: SoundNumber,
    /// Sound of a new source, until its thread takes it.
    new_sound: Option<Option<AudioQueue>>,
    closed: bool,
}

/// Hub of an outgoing video.
pub(crate) struct Hub {
    state: Mutex<State>,
    bell: Arc<Bell>,
    started: Instant,
    /// Age of the video when the hub was created: zero, except in the tests
    /// that simulate a long share.
    age: Duration,
    /// Last image shared, as captured: what the user sees of their own share
    /// (F459).
    shown: watch::Sender<Option<Arc<VideoFrame>>>,
    ended: watch::Sender<bool>,
}

impl Hub {
    /// Hub without a source yet, under the server's ceiling `cap`.
    pub(super) fn new(cap: VideoBitrate, age: Duration) -> Self {
        let state = State {
            clock: StreamClock::default(),
            source: SourceNumber::default(),
            since: Duration::ZERO,
            image: None,
            captured: 0,
            rules: Rules {
                cap,
                smoothness: Smoothness::default(),
            },
            link: None,
            sound: SoundNumber::default(),
            new_sound: None,
            closed: false,
        };
        Self {
            state: Mutex::new(state),
            bell: Arc::default(),
            started: Instant::now(),
            age,
            shown: watch::channel(None).0,
            ended: watch::channel(false).0,
        }
    }

    /// Another source from now on, whose first image is `first` if it already
    /// has one. Nothing of the previous one goes out any more.
    pub(super) fn take_over(&self, first: Option<VideoFrame>, takeover: Takeover) -> SourceNumber {
        let source = self.change(|state, now| {
            state.source.0 += 1;
            state.clock.restart_source();
            state.since = state.clock.tick(now);
            state.image = None;
            state.rules.smoothness = takeover.smoothness;
            if let NewSound::Replaced(mut queue) = takeover.sound {
                // Heard before the click: thrown away.
                if let Some(queue) = &mut queue {
                    queue.clear();
                }
                state.sound.0 += 1;
                if !state.closed {
                    state.new_sound = Some(queue);
                }
            }
            self.ended.send_replace(false);
            state.source
        });
        if let Some(frame) = first {
            self.push(source, frame);
        }
        source
    }

    /// Image captured by the source `source`.
    pub(super) fn push(&self, source: SourceNumber, frame: VideoFrame) -> Delivery {
        self.change(|state, now| {
            if state.closed || state.source != source {
                return Delivery::Closed;
            }
            let at = state.clock.capture(frame.timestamp(), now);
            let frame = frame.with_timestamp(at);
            self.shown.send_replace(Some(Arc::new(frame.clone())));
            state.captured += 1;
            let number = state.captured;
            state.image = Some(Captured { number, frame });
            Delivery::Queued
        })
    }

    /// The source `source` stopped by itself.
    pub(super) fn end(&self, source: SourceNumber) {
        // Said under the lock: a source that takes over meanwhile must not
        // pass for ended.
        let state = self.state();
        if state.source == source {
            self.ended.send_replace(true);
        }
    }

    /// Session to send to, or none while it is lost.
    pub(super) fn plug(&self, link: Option<MediaOutlet>) {
        self.change(|state, _| state.link = link.map(Arc::new));
    }

    /// New ceiling of the server.
    pub(super) fn set_cap(&self, cap: VideoBitrate) {
        self.change(|state, _| state.rules.cap = cap);
    }

    /// The video is over: its threads stop.
    pub(super) fn close(&self) {
        self.change(|state, _| {
            state.closed = true;
            state.link = None;
            state.image = None;
            // Its thread may stop without taking it: closed here, or its
            // source would never know.
            state.new_sound = None;
        });
    }

    /// What there is to encode; `None` once the video is over.
    pub(super) fn glance(&self) -> Option<Glance> {
        let state = self.state();
        (!state.closed).then(|| Glance {
            now: self.now(),
            source: state.source,
            image: state.image.clone(),
            rules: state.rules,
            link: state.link.clone(),
        })
    }

    /// Dates again an image of `source` encoded at `now`, after every instant
    /// given so far; `None` if that source is no longer the one shared.
    pub(super) fn date_again(
        &self,
        source: SourceNumber,
        frame: VideoFrame,
        now: Duration,
    ) -> Option<VideoFrame> {
        let mut state = self.state();
        (state.source == source).then(|| frame.with_timestamp(state.clock.tick(now)))
    }

    /// Hands an encoded image to the session `link`.
    pub(super) fn send(
        &self,
        version: VideoVersion,
        encoded: EncodedFrame,
        link: &Arc<MediaOutlet>,
    ) -> Fate {
        let state = self.state();
        if encoded.timestamp() < state.since {
            return Fate::Stale;
        }
        match &state.link {
            Some(current) if Arc::ptr_eq(current, link) && link.picture(version, encoded) => {
                Fate::Sent
            }
            _ => Fate::Lost,
        }
    }

    /// Sound that replaces the previous one, with the instant of the change;
    /// `None` if nothing changed.
    pub(super) fn take_sound(&self) -> Option<(SoundNumber, Option<AudioQueue>, Duration)> {
        let mut state = self.state();
        let queue = state.new_sound.take()?;
        Some((state.sound, queue, self.now()))
    }

    /// Is a frame of the sound `sound` to be encoded? Not while nobody
    /// receives the video (F468).
    pub(super) fn hears(&self, sound: SoundNumber) -> bool {
        self.listening(&self.state(), sound).is_some()
    }

    /// Hands an encoded frame of the sound `sound` to the session; lost if
    /// it is not wanted any more, like a late packet.
    pub(super) fn send_sound(&self, sound: SoundNumber, frame: OutgoingFrame) {
        let state = self.state();
        if let Some(link) = self.listening(&state, sound) {
            link.sound(frame);
        }
    }

    fn listening<'a>(&self, state: &'a State, sound: SoundNumber) -> Option<&'a MediaOutlet> {
        let link = state.link.as_deref().filter(|_| state.sound == sound)?;
        link.signals().is_watched().then_some(link)
    }

    /// Is the video over?
    pub(super) fn is_closed(&self) -> bool {
        self.state().closed
    }

    /// Rung at each change.
    pub(super) fn bell(&self) -> &Arc<Bell> {
        &self.bell
    }

    /// Instant of the common clock.
    pub(super) fn now(&self) -> Duration {
        self.age + self.started.elapsed()
    }

    /// Last image shared, as captured.
    pub(super) fn shown(&self) -> LatestFrame {
        self.shown.subscribe()
    }

    /// Becomes `true` when the shared source stops by itself.
    pub(super) fn ended(&self) -> watch::Receiver<bool> {
        self.ended.subscribe()
    }

    /// Changes something, then wakes the encoding threads.
    fn change<T>(&self, change: impl FnOnce(&mut State, Duration) -> T) -> T {
        let mut state = self.state();
        let now = self.now();
        let result = change(&mut state, now);
        drop(state);
        self.bell.ring();
        result
    }

    /// Held for a few assignments at most: never during an encoding.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl std::fmt::Debug for Hub {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Hub")
            .field("source", &self.state().source)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
