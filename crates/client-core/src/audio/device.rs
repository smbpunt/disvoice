//! Boundary with the audio devices (F22): opening traits,
//! implemented by cpal and by the test devices, and lock-free
//! ring buffers between the real-time callbacks and the processing
//! thread.
//!
//! On the real-time callback side, [`CaptureSink::write`] and [`PlaybackSource::fill`]
//! neither allocate nor take any lock: sample conversion,
//! downmix to mono (microphone) or spreading a stereo frame over the channels
//! (speaker), then wait-free `push`/`pop` in the buffer. The
//! rate change happens on the processing thread side.
//!
//! Playback is stereo (screen-share sound, F123): the speaker buffer
//! carries `[left, right]` frames, written a block at a time, so
//! that the callback never reads half a frame.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rtrb::{Consumer, Producer, RingBuffer};
use serde::{Deserialize, Serialize};

use super::AudioError;
use super::settings::DeviceChoice;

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
    /// Opens and starts capture on a device.
    fn open_input(&self, choice: &DeviceChoice) -> Result<CaptureLink, AudioError>;
}

/// Output devices.
pub(crate) trait OutputDevices: Send + Sync {
    /// Available output devices.
    fn outputs(&self) -> Result<Vec<DeviceInfo>, AudioError>;
    /// Opens and starts playback on a device.
    fn open_output(&self, choice: &DeviceChoice) -> Result<PlaybackLink, AudioError>;
}

/// Input and output devices of the engine.
pub(crate) struct Devices {
    pub(crate) inputs: Box<dyn InputDevices>,
    pub(crate) outputs: Box<dyn OutputDevices>,
}

/// Open stream; dropping it stops the device.
pub(crate) type StreamGuard = Box<dyn Send>;

/// Real-time end of capture: microphone callback.
pub(crate) struct CaptureSink {
    producer: Producer<f32>,
    channels: usize,
}

impl CaptureSink {
    /// Writes interleaved samples, downmixed to mono. If the processing
    /// thread no longer keeps up, the excess is lost.
    pub(crate) fn write<T: Copy>(&mut self, data: &[T], to_f32: fn(T) -> f32) {
        for frame in data.chunks_exact(self.channels) {
            let sum: f32 = frame.iter().map(|&sample| to_f32(sample)).sum();
            if self.producer.push(sum / self.channels as f32).is_err() {
                return;
            }
        }
    }
}

/// "Processing" end of capture.
pub(crate) struct CaptureLink {
    pub(crate) consumer: Consumer<f32>,
    pub(crate) sample_rate: u32,
    _stream: StreamGuard,
}

/// Capture buffer for a device at `sample_rate` Hz and `channels`
/// channels; `stream` is kept open as long as the link lives.
pub(crate) fn capture_ring(
    sample_rate: u32,
    channels: u16,
) -> (CaptureSink, impl FnOnce(StreamGuard) -> CaptureLink) {
    let (producer, consumer) = RingBuffer::new(ring_capacity(sample_rate));
    let sink = CaptureSink {
        producer,
        channels: usize::from(channels.max(1)),
    };
    let link = move |stream| CaptureLink {
        consumer,
        sample_rate,
        _stream: stream,
    };
    (sink, link)
}

/// Stereo frame played: left, right.
pub(crate) type StereoSample = [f32; 2];

/// Real-time end of playback: speaker callback.
pub(crate) struct PlaybackSource {
    consumer: Consumer<StereoSample>,
    channels: usize,
    /// Largest call seen, shared with [`PlaybackLink::period`].
    period: Arc<AtomicUsize>,
}

impl PlaybackSource {
    /// Fills an interleaved buffer: a mono device receives the average
    /// of the two channels, a stereo or larger device receives left and
    /// right on its first two channels and the average on the others;
    /// silence if the processing thread is late.
    pub(crate) fn fill<T: Copy>(&mut self, data: &mut [T], from_f32: fn(f32) -> T) {
        // Wait-free atomic operation: allowed in the callback.
        self.period
            .fetch_max(data.len() / self.channels, Ordering::Relaxed);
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
}

/// "Processing" end of playback.
pub(crate) struct PlaybackLink {
    pub(crate) producer: Producer<StereoSample>,
    pub(crate) sample_rate: u32,
    period: Arc<AtomicUsize>,
    _stream: StreamGuard,
}

impl PlaybackLink {
    /// Stereo frames waiting to be played.
    pub(crate) fn queued(&self) -> usize {
        self.producer.buffer().capacity() - self.producer.slots()
    }

    /// Largest number of samples (per channel) requested at once by
    /// the speaker callback; 0 before the first call.
    pub(crate) fn period(&self) -> usize {
        self.period.load(Ordering::Relaxed)
    }
}

/// Playback buffer for a device at `sample_rate` Hz and `channels`
/// channels.
pub(crate) fn playback_ring(
    sample_rate: u32,
    channels: u16,
) -> (PlaybackSource, impl FnOnce(StreamGuard) -> PlaybackLink) {
    let (producer, consumer) = RingBuffer::<StereoSample>::new(ring_capacity(sample_rate));
    let period = Arc::new(AtomicUsize::new(0));
    let source = PlaybackSource {
        consumer,
        channels: usize::from(channels.max(1)),
        period: Arc::clone(&period),
    };
    let link = move |stream| PlaybackLink {
        producer,
        sample_rate,
        period,
        _stream: stream,
    };
    (source, link)
}

fn ring_capacity(sample_rate: u32) -> usize {
    (sample_rate as usize * RING_MS as usize / 1000).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(sample: f32) -> f32 {
        sample
    }

    #[test]
    fn capture_is_mixed_down_to_mono() {
        let (mut sink, link) = capture_ring(48_000, 2);
        let mut link = link(Box::new(()));
        sink.write(&[0.2f32, 0.4, 1.0, -1.0, 0.5], identity);
        assert!((link.consumer.pop().unwrap() - 0.3).abs() < 1e-6);
        assert_eq!(link.consumer.pop(), Ok(0.0));
        // The incomplete frame is ignored.
        assert!(link.consumer.pop().is_err());

        let (mut sink, link) = capture_ring(16_000, 1);
        let mut link = link(Box::new(()));
        sink.write(&[i16::MAX, i16::MIN], |sample| f32::from(sample) / 32_768.0);
        assert!((link.consumer.pop().unwrap() - 1.0).abs() < 1e-3);
        assert_eq!(link.consumer.pop(), Ok(-1.0));
    }

    #[test]
    fn a_full_ring_drops_samples_instead_of_blocking() {
        let (mut sink, link) = capture_ring(1_000, 1);
        let link = link(Box::new(()));
        sink.write(&[0.5f32; 1_000], identity);
        assert_eq!(link.consumer.slots(), 200);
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
        // The largest callback call is retained, per channel.
        assert_eq!(link.period(), 2);
        source.fill(&mut [0i16; 2], |sample| sample as i16);
        assert_eq!(link.period(), 2);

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
}
