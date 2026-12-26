//! Boundary with the audio devices (F22): opening traits,
//! implemented by cpal and by the test devices, and lock-free
//! playback ring buffer between the speaker callback and the processing
//! thread (the capture one is in `input_ring`).
//!
//! On the real-time callback side, [`PlaybackSource::fill`] neither
//! allocates nor takes any lock: wait-free `pop` in the buffer, then sample
//! conversion and spreading of a stereo frame over the channels. The rate
//! change happens on the processing thread side.
//!
//! Playback is stereo (screen-share sound, F123): the speaker buffer
//! carries `[left, right]` frames, written a block at a time, so
//! that the callback never reads half a frame.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rtrb::{Consumer, Producer, RingBuffer};
use serde::{Deserialize, Serialize};

use super::AudioError;
use super::call_length::CallLength;
use super::call_window::CallWindow;
use super::clock::Clock;
use super::input_ring::CaptureLink;
use super::settings::DeviceChoice;
#[cfg(all(test, feature = "share"))]
use super::test_buffers::Buffer;

/// Audio duration that a ring buffer can hold, in ms.
const RING_MS: u32 = 200;

/// Audio device offered to the user (F22).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// Stable identifier, to keep in [`DeviceChoice::Device`].
    pub id: String,
    /// Nom lisible.
    pub name: String,
}

/// Input devices.
pub(crate) trait InputDevices: Send + Sync {
    /// Available input devices.
    fn inputs(&self) -> Result<Vec<DeviceInfo>, AudioError>;
    /// Does this device take [`CallLength::Short`]? `false` if it is unknown.
    fn takes_short_calls(&self, choice: &DeviceChoice) -> bool;
    /// Opens and starts capture on a device; what it captures is dated by
    /// `clock`.
    fn open_input(
        &self,
        choice: &DeviceChoice,
        clock: Arc<dyn Clock>,
        calls: CallLength,
    ) -> Result<CaptureLink, AudioError>;
}

/// Output devices.
pub(crate) trait OutputDevices: Send + Sync {
    /// Available output devices.
    fn outputs(&self) -> Result<Vec<DeviceInfo>, AudioError>;
    /// Does this device take [`CallLength::Short`]? `false` if it is unknown.
    fn takes_short_calls(&self, choice: &DeviceChoice) -> bool;
    /// Opens and starts playback on a device.
    fn open_output(
        &self,
        choice: &DeviceChoice,
        calls: CallLength,
    ) -> Result<PlaybackLink, AudioError>;
}

/// Input and output devices of the engine.
pub(crate) struct Devices {
    pub(crate) inputs: Box<dyn InputDevices>,
    pub(crate) outputs: Box<dyn OutputDevices>,
}

/// Open stream; dropping it stops the device.
pub(crate) type StreamGuard = Box<dyn Send>;

/// Stereo frame played: left, right.
pub(crate) type StereoSample = [f32; 2];

/// Real-time end of playback: speaker callback.
pub(crate) struct PlaybackSource {
    consumer: Consumer<StereoSample>,
    channels: usize,
    /// Recent calls, for the lead to keep.
    window: CallWindow,
    calls: Arc<SpeakerCalls>,
}

/// Frames requested by the speaker callback, told to the processing thread; 0
/// for what has not happened yet.
#[derive(Default)]
struct SpeakerCalls {
    /// Largest recent call.
    period: AtomicUsize,
    /// First two calls since the opening.
    first: [AtomicUsize; 2],
}

impl PlaybackSource {
    /// Buffers the speaker callback reads from. Every field is named: a new
    /// one does not compile until it is sorted here.
    #[cfg(all(test, feature = "share"))]
    pub(crate) fn buffers(&self) -> Vec<Buffer> {
        let Self {
            consumer,
            channels: _,
            window: _,
            calls: _,
        } = self;
        vec![Buffer::of_ring(consumer.buffer())]
    }

    /// Fills the whole buffer, or reads nothing and returns `false` as long as
    /// the processing thread has not written that much. For a test that
    /// compares what is played: on a loaded machine, the holes [`Self::fill`]
    /// leaves when the thread is late say nothing about the sound. Once the
    /// stream is closed, silence follows what was written.
    #[cfg(test)]
    pub(crate) fn fill_written(&mut self, data: &mut [f32]) -> bool {
        let ready = self.closed() || self.consumer.slots() * self.channels >= data.len();
        if ready {
            self.fill(data, |sample| sample);
        }
        ready
    }

    /// The other end is gone: nothing more will be written.
    #[cfg(test)]
    pub(crate) fn closed(&self) -> bool {
        self.consumer.is_abandoned()
    }

    /// Fills an interleaved buffer: a mono device receives the average
    /// of the two channels, a stereo or larger device receives left and
    /// right on its first two channels and the average on the others;
    /// silence if the processing thread is late.
    pub(crate) fn fill<T: Copy>(&mut self, data: &mut [T], from_f32: fn(f32) -> T) {
        self.note_call(data.len() / self.channels);
        for frame in data.chunks_exact_mut(self.channels) {
            let [left, right] = self.consumer.pop().unwrap_or([0.0; 2]);
            let middle = from_f32((left + right) * 0.5);
            match frame {
                [only] => *only = middle,
                [first, second, rest @ ..] => {
                    *first = from_f32(left);
                    *second = from_f32(right);
                    rest.fill(middle);
                }
                [] => {}
            }
        }
    }

    /// Tells the processing thread how much was just requested; wait-free
    /// atomic operations only: allowed in the callback.
    fn note_call(&mut self, frames: usize) {
        if frames == 0 {
            return;
        }
        let period = self.window.record(frames);
        self.calls.period.store(period, Ordering::Relaxed);
        // Written by this callback alone: no other write can come in between.
        let unset = |size: &&AtomicUsize| size.load(Ordering::Relaxed) == 0;
        if let Some(size) = self.calls.first.iter().find(unset) {
            size.store(frames, Ordering::Relaxed);
        }
    }
}

/// Have the sizes of the first two calls been read?
#[derive(Clone, Copy, PartialEq, Eq)]
enum FirstCalls {
    Awaited,
    Taken,
}

/// "Processing" end of playback.
pub(crate) struct PlaybackLink {
    pub(crate) producer: Producer<StereoSample>,
    pub(crate) sample_rate: u32,
    calls: Arc<SpeakerCalls>,
    first_calls: FirstCalls,
    _stream: StreamGuard,
}

impl PlaybackLink {
    /// Stereo frames waiting to be played.
    pub(crate) fn queued(&self) -> usize {
        self.producer.buffer().capacity() - self.producer.slots()
    }

    /// Largest number of samples (per channel) recently requested at once by
    /// the speaker callback ([`CallWindow`]); 0 before the first call.
    pub(crate) fn period(&self) -> usize {
        self.calls.period.load(Ordering::Relaxed)
    }

    /// Sizes of the first two calls of the speaker callback, in frames: given
    /// once per opening, as soon as both are known.
    pub(crate) fn take_first_calls(&mut self) -> Option<[usize; 2]> {
        if self.first_calls == FirstCalls::Taken {
            return None;
        }
        let sizes = self
            .calls
            .first
            .each_ref()
            .map(|size| size.load(Ordering::Relaxed));
        if sizes.contains(&0) {
            return None;
        }
        self.first_calls = FirstCalls::Taken;
        Some(sizes)
    }
}

/// Playback buffer for a device at `sample_rate` Hz and `channels`
/// channels.
pub(crate) fn playback_ring(
    sample_rate: u32,
    channels: u16,
) -> (PlaybackSource, impl FnOnce(StreamGuard) -> PlaybackLink) {
    let (producer, consumer) = RingBuffer::<StereoSample>::new(ring_capacity(sample_rate));
    let calls = Arc::new(SpeakerCalls::default());
    let source = PlaybackSource {
        consumer,
        channels: usize::from(channels.max(1)),
        window: CallWindow::new(sample_rate),
        calls: Arc::clone(&calls),
    };
    let link = move |stream| PlaybackLink {
        producer,
        sample_rate,
        calls,
        first_calls: FirstCalls::Awaited,
        _stream: stream,
    };
    (source, link)
}

pub(super) fn ring_capacity(sample_rate: u32) -> usize {
    (sample_rate as usize * RING_MS as usize / 1000).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(sample: f32) -> f32 {
        sample
    }

    #[test]
    fn stereo_is_spread_over_the_device_channels_with_silence_on_underrun() {
        let (mut source, link) = playback_ring(48_000, 2);
        let mut link = link(Box::new(()));
        link.producer.push([0.25, 0.5]).unwrap();
        assert_eq!(link.queued(), 1);
        let mut out = [9i16; 4];
        source.fill(&mut out, |sample| (sample * 32_767.0) as i16);
        assert_eq!(out, [8_191, 16_383, 0, 0]);
        assert_eq!(link.queued(), 0);

        // Mono: the average; beyond two channels, the average too.
        let (mut mono, link) = playback_ring(48_000, 1);
        let mut link = link(Box::new(()));
        link.producer.push([0.25, 0.75]).unwrap();
        let mut out = [0.0f32; 1];
        mono.fill(&mut out, identity);
        assert_eq!(out, [0.5]);
        let (mut surround, link) = playback_ring(48_000, 4);
        let mut link = link(Box::new(()));
        link.producer.push([0.25, 0.75]).unwrap();
        let mut out = [0.0f32; 4];
        surround.fill(&mut out, identity);
        assert_eq!(out, [0.25, 0.75, 0.5, 0.5]);
    }

    /// The lead follows the recent calls, counted per channel: up at once, down
    /// once the long call is old; reopening the device starts afresh.
    #[test]
    fn the_period_is_the_largest_recent_call() {
        let open = || {
            let (source, link) = playback_ring(48_000, 2);
            (source, link(Box::new(())))
        };
        let call = |source: &mut PlaybackSource, frames: usize| {
            source.fill(&mut vec![0.0f32; frames * 2], identity);
        };
        let (mut source, link) = open();
        assert_eq!(link.period(), 0);
        call(&mut source, 1_056);
        assert_eq!(link.period(), 1_056);
        call(&mut source, 480);
        assert_eq!(link.period(), 480, "the first call does not last");
        call(&mut source, 1_920);
        assert_eq!(link.period(), 1_920);
        call(&mut source, 0);
        assert_eq!(link.period(), 1_920);
        for _ in 0..90 {
            call(&mut source, 480);
        }
        assert_eq!(link.period(), 1_920);
        for _ in 0..115 {
            call(&mut source, 480);
        }
        assert_eq!(link.period(), 480);

        let (mut reopened, link) = open();
        assert_eq!(link.period(), 0);
        call(&mut reopened, 1_056);
        call(&mut reopened, 480);
        assert_eq!(link.period(), 480);
    }

    #[test]
    fn the_first_two_calls_are_told_once() {
        let (mut source, link) = playback_ring(48_000, 2);
        let mut link = link(Box::new(()));
        assert_eq!(link.take_first_calls(), None);
        for (frames, told) in [
            (1_056, None),
            (0, None),
            (480, Some([1_056, 480])),
            (512, None),
        ] {
            source.fill(&mut vec![0.0f32; frames * 2], identity);
            assert_eq!(link.take_first_calls(), told, "after {frames} frames");
        }
    }
}
