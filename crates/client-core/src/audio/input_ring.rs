//! Lock-free ring buffer between the microphone callback and the processing
//! thread, with the instant each call was captured: at the opening of the
//! microphone, what was captured before is thrown away (F447), including
//! what the system had not delivered yet.
//!
//! Real-time side, [`CaptureSink::write`] neither allocates nor takes a
//! lock: sample conversion, downmix to mono, then wait-free `push`es. The
//! rate change happens on the processing thread side.

use std::sync::Arc;
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};

use super::clock::Clock;
use super::device::{StreamGuard, ring_capacity};
#[cfg(all(test, feature = "share"))]
use super::test_buffers::Buffer;

/// Calls of the microphone callback waiting to be read: more than the
/// buffer lasts, even with very small calls.
const CALLS: usize = 1024;

/// Largest age believed: a device whose clock says nonsense must not keep
/// the microphone closed.
const MAX_AGE: Duration = Duration::from_secs(1);

/// When the samples of a callback call were captured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    /// Samples of the call kept in the buffer.
    len: usize,
    /// Instant of the call.
    written_at: Duration,
    /// Age of its first sample at that instant. Kept apart: the sample may
    /// be older than the origin of the clock.
    age: Duration,
}

impl Stamp {
    /// Samples of the call captured before `instant`, at `sample_rate` Hz.
    pub(crate) fn captured_before(&self, instant: Duration, sample_rate: u32) -> usize {
        let elapsed = (instant + self.age).saturating_sub(self.written_at);
        let samples = (elapsed.as_secs_f64() * f64::from(sample_rate)).ceil();
        // Saturating conversion.
        (samples as usize).min(self.len)
    }
}

/// Real-time end of capture: microphone callback.
pub(crate) struct CaptureSink {
    samples: Producer<f32>,
    stamps: Producer<Stamp>,
    channels: usize,
    sample_rate: u32,
    clock: Arc<dyn Clock>,
}

impl CaptureSink {
    /// Writes interleaved samples, downmixed to mono, captured during the
    /// period that has just ended.
    #[cfg(test)]
    pub(crate) fn write<T: Copy>(&mut self, data: &[T], to_f32: fn(T) -> f32) {
        self.write_aged(data, None, to_f32);
    }

    /// Buffers the microphone callback writes to. Every field is named: a new
    /// one does not compile until it is sorted here.
    #[cfg(all(test, feature = "share"))]
    pub(crate) fn buffers(&self) -> Vec<Buffer> {
        let Self {
            samples,
            stamps,
            channels: _,
            sample_rate: _,
            clock: _,
        } = self;
        vec![
            Buffer::of_ring(samples.buffer()),
            Buffer::of_ring(stamps.buffer()),
        ]
    }

    /// Writes interleaved samples, downmixed to mono, whose first one was
    /// captured `age` ago according to the device. Without a timestamp, or
    /// with one that contradicts the length of the call, one input period.
    /// If the processing thread no longer keeps up, the excess is lost.
    pub(crate) fn write_aged<T: Copy>(
        &mut self,
        data: &[T],
        age: Option<Duration>,
        to_f32: fn(T) -> f32,
    ) {
        if self.stamps.is_full() {
            return;
        }
        let written_at = self.clock.now();
        let frames = data.len() / self.channels;
        let period = Duration::from_secs_f64(frames as f64 / f64::from(self.sample_rate));
        let age = age.unwrap_or(period).min(MAX_AGE).max(period);
        let mut len = 0;
        for frame in data.chunks_exact(self.channels) {
            let sum: f32 = frame.iter().map(|&sample| to_f32(sample)).sum();
            if self.samples.push(sum / self.channels as f32).is_err() {
                break;
            }
            len += 1;
        }
        // After its samples: the reader finds them all. The room was checked
        // above and only this side fills the queue.
        let _ = self.stamps.push(Stamp {
            len,
            written_at,
            age,
        });
    }
}

/// "Processing" end of capture.
pub(crate) struct CaptureLink {
    samples: Consumer<f32>,
    stamps: Consumer<Stamp>,
    pub(crate) sample_rate: u32,
    _stream: StreamGuard,
}

impl CaptureLink {
    /// Appends the samples of the next callback call to `output` and says
    /// when they were captured; `None` if everything has been read.
    pub(crate) fn read_call(&mut self, output: &mut Vec<f32>) -> Option<Stamp> {
        let stamp = self.stamps.pop().ok()?;
        output.extend((0..stamp.len).map_while(|_| self.samples.pop().ok()));
        Some(stamp)
    }
}

/// Capture buffer for a device at `sample_rate` Hz and `channels` channels,
/// dated by `clock`; `stream` is kept open as long as the link lives.
pub(crate) fn capture_ring(
    sample_rate: u32,
    channels: u16,
    clock: Arc<dyn Clock>,
) -> (CaptureSink, impl FnOnce(StreamGuard) -> CaptureLink) {
    let (samples, read_samples) = RingBuffer::new(ring_capacity(sample_rate));
    let (stamps, read_stamps) = RingBuffer::new(CALLS);
    let sink = CaptureSink {
        samples,
        stamps,
        channels: usize::from(channels.max(1)),
        sample_rate: sample_rate.max(1),
        clock,
    };
    let link = move |stream| CaptureLink {
        samples: read_samples,
        stamps: read_stamps,
        sample_rate,
        _stream: stream,
    };
    (sink, link)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::clock::ManualClock;

    fn identity(sample: f32) -> f32 {
        sample
    }

    fn ring(sample_rate: u32, channels: u16) -> (CaptureSink, CaptureLink, ManualClock) {
        let clock = ManualClock::default();
        let (sink, link) = capture_ring(sample_rate, channels, Arc::new(clock.clone()));
        (sink, link(Box::new(())), clock)
    }

    #[test]
    fn capture_is_mixed_down_to_mono() {
        let (mut sink, mut link, _) = ring(48_000, 2);
        sink.write(&[0.2f32, 0.4, 1.0, -1.0, 0.5], identity);
        let mut read = Vec::new();
        assert!(link.read_call(&mut read).is_some());
        // The incomplete frame is ignored.
        assert_eq!(read.len(), 2);
        assert!((read[0] - 0.3).abs() < 1e-6);
        assert_eq!(read[1], 0.0);
        assert!(link.read_call(&mut read).is_none());

        let (mut sink, mut link, _) = ring(16_000, 1);
        sink.write(&[i16::MAX, i16::MIN], |sample| f32::from(sample) / 32_768.0);
        read.clear();
        assert!(link.read_call(&mut read).is_some());
        assert!((read[0] - 1.0).abs() < 1e-3);
        assert_eq!(read[1], -1.0);
    }

    #[test]
    fn a_full_ring_drops_samples_instead_of_blocking() {
        let (mut sink, mut link, _) = ring(1_000, 1);
        sink.write(&[0.5f32; 1_000], identity);
        let mut read = Vec::new();
        assert!(link.read_call(&mut read).is_some());
        assert_eq!(read.len(), 200);
        for _ in 0..CALLS + 5 {
            sink.write(&[0.5f32; 0], identity);
        }
        assert_eq!(
            std::iter::from_fn(|| link.read_call(&mut read)).count(),
            CALLS
        );
    }

    /// F447: the samples captured before an instant are counted from the
    /// device's timestamp, or from one input period without one; an age
    /// shorter than the call, or absurd, is not believed.
    #[test]
    fn samples_are_dated_from_the_device_timestamp_or_one_period() {
        let (mut sink, mut link, clock) = ring(48_000, 1);
        let ms = Duration::from_millis;
        clock.advance(ms(100));
        let data = [0.1f32; 480];
        for age in [None, Some(ms(25)), Some(ms(1)), Some(Duration::MAX)] {
            sink.write_aged(&data, age, identity);
        }
        let mut read = Vec::new();
        let mut next = || link.read_call(&mut read).expect("call");
        let period = next();
        assert_eq!(period.captured_before(ms(90), 48_000), 0);
        assert_eq!(period.captured_before(ms(95), 48_000), 240);
        assert_eq!(period.captured_before(ms(100), 48_000), 480);
        let late = next();
        assert_eq!(late.captured_before(ms(80), 48_000), 240);
        assert_eq!(late.captured_before(ms(85), 48_000), 480);
        assert_eq!(next(), period, "shorter than the call");
        let absurd = next();
        assert_eq!(absurd.captured_before(ms(0), 48_000), 480);
        // One second later at most, the microphone is heard again.
        clock.advance(ms(1_100));
        sink.write_aged(&data, Some(Duration::MAX), identity);
        assert_eq!(next().captured_before(ms(100), 48_000), 0);
    }
}
