//! Fakes of the share chain traits, for tests: animated test pattern
//! (screen source), stereo beep (share sound), and test H.264 codec
//! (OpenH264 built from source, test dependency only).
//!
//! The pattern carries its number and a plain label (a row of black
//! and white squares), read back after decoding: a test knows which image it
//! compares to which other, even after losses or a switch.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use disvoice_protocol::ShareSource;

use super::MediaError;
use super::frame::{ColorRange, FrameSize, VideoFrame};
use super::traits::{
    CaptureRequest, Delivery, FrameSink, ScreenSource, ShareAudioSink, ShareAudioSource,
};

pub(crate) mod camera;
mod codec;

pub(crate) use codec::{OpenH264Decoder, OpenH264Encoder};

/// Bits of the frame number written into the pattern.
const INDEX_BITS: u32 = 16;

/// Bits of the label (who shares) written into the pattern.
const TAG_BITS: u32 = 4;

/// Squares of the coded row.
const CODE_BLOCKS: u32 = INDEX_BITS + TAG_BITS;

/// Beep frequencies: left and right.
pub(crate) const BEEP_HZ: (f32, f32) = (440.0, 1_000.0);

/// Frame `index` of the pattern labelled `tag`: scrolling gradient, moving
/// square, and coded row at the top.
pub(crate) fn pattern(size: FrameSize, tag: u8, index: u32) -> VideoFrame {
    let (width, height) = (size.width() as usize, size.height() as usize);
    let mut data = vec![128u8; size.nv12_len()];
    let block = width / (CODE_BLOCKS as usize + 4);
    let code = u32::from(tag) << INDEX_BITS | (index & ((1 << INDEX_BITS) - 1));
    let shift = index as usize * 4;
    let square = (
        index as usize * 8 % width.saturating_sub(block).max(1),
        height / 2,
    );
    let (luma, chroma) = data.split_at_mut(width * height);
    for (y, row) in luma.chunks_exact_mut(width).enumerate() {
        for (x, pixel) in row.iter_mut().enumerate() {
            *pixel = if y < block {
                let bit = x / block;
                if bit < CODE_BLOCKS as usize && code >> bit & 1 == 1 {
                    235
                } else {
                    16
                }
            } else if (square.0..square.0 + block).contains(&x)
                && (square.1..square.1 + block).contains(&y)
            {
                220
            } else {
                (40 + ((x + shift) * 140 / width + y * 40 / height) % 160) as u8
            };
        }
    }
    for (y, row) in chroma.chunks_exact_mut(width).enumerate() {
        if y * 2 < block {
            continue;
        }
        for (x, pair) in row.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            pair[0] = (96 + (x * 2 * 64 / width)) as u8;
            pair[1] = (160 - (y * 2 * 64 / height)) as u8;
        }
    }
    let timestamp = Duration::from_secs(1) * index / 30;
    VideoFrame::new(size, ColorRange::Limited, timestamp, data)
        .expect("invariant: planes sized to the image")
}

/// Reads back the label and number of a pattern image, decoded or not.
pub(crate) fn read_pattern(frame: &VideoFrame) -> (u8, u32) {
    let width = frame.size().width() as usize;
    let block = width / (CODE_BLOCKS as usize + 4);
    let row = &frame.luma()[(block / 2) * width..][..width];
    let code = (0..CODE_BLOCKS).fold(0u32, |code, bit| {
        let x = bit as usize * block + block / 2;
        code | u32::from(row[x] > 128) << bit
    });
    ((code >> INDEX_BITS) as u8, code & ((1 << INDEX_BITS) - 1))
}

/// Peak signal-to-noise ratio of the luma of two images of the same
/// size, in dB.
pub(crate) fn psnr(sent: &VideoFrame, received: &VideoFrame) -> f64 {
    assert_eq!(sent.size(), received.size());
    let error: f64 = sent
        .luma()
        .iter()
        .zip(received.luma())
        .map(|(a, b)| (f64::from(*a) - f64::from(*b)).powi(2))
        .sum();
    let mse = error / sent.luma().len() as f64;
    if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0f64 * 255.0 / mse).log10()
    }
}

/// Thread of a test source, stopped when the source is dropped.
struct Feeder {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Feeder {
    fn spawn(body: impl FnOnce(Arc<AtomicBool>) + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::spawn(move || body(flag));
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Feeder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Test screen source: the pattern, at the requested rate.
pub(crate) struct TestPattern {
    size: FrameSize,
    tag: u8,
    feeder: Option<Feeder>,
}

impl TestPattern {
    /// Pattern of `size`, labelled `tag`.
    pub(crate) fn new(size: FrameSize, tag: u8) -> Self {
        Self {
            size,
            tag,
            feeder: None,
        }
    }

    /// Label of the pattern.
    pub(crate) fn tag(&self) -> u8 {
        self.tag
    }
}

impl Clone for TestPattern {
    /// The same pattern, not started.
    fn clone(&self) -> Self {
        Self::new(self.size, self.tag)
    }
}

impl ScreenSource for TestPattern {
    fn kind(&self) -> ShareSource {
        ShareSource::Screen
    }

    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        let size = self.size.fit_within(request.max_size);
        let tag = self.tag;
        let interval = Duration::from_secs(1) / request.frame_rate.max(1);
        self.feeder = Some(Feeder::spawn(move |stop| {
            let start = Instant::now();
            let mut index = 0u32;
            while !stop.load(Ordering::Relaxed) {
                let frame = pattern(size, tag, index);
                let frame = frame.with_timestamp(interval * index);
                if sink.push(frame) == Delivery::Closed {
                    return;
                }
                index += 1;
                let next = start + interval * index;
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
        }));
        Ok(())
    }

    fn again(&self) -> Box<dyn ScreenSource> {
        Box::new(self.clone())
    }
}

/// Frequency and amplitude of a tone.
type Tone = (f32, f32);

/// Test sound, in real time: by default 440 Hz on the left, 1 kHz lower on
/// the right.
pub(crate) struct StereoBeep {
    tones: [Tone; 2],
    feeder: Option<Feeder>,
}

impl Default for StereoBeep {
    fn default() -> Self {
        Self {
            tones: [(BEEP_HZ.0, 0.5), (BEEP_HZ.1, 0.2)],
            feeder: None,
        }
    }
}

impl StereoBeep {
    /// The same tone in both ears, low enough for three of them.
    pub(crate) fn tone(frequency: f32) -> Self {
        Self {
            tones: [(frequency, 0.2); 2],
            feeder: None,
        }
    }
}

impl ShareAudioSource for StereoBeep {
    fn again(&self) -> Box<dyn ShareAudioSource> {
        Box::new(Self {
            tones: self.tones,
            feeder: None,
        })
    }

    fn start(&mut self, mut sink: ShareAudioSink) -> Result<(), MediaError> {
        let tones = self.tones;
        self.feeder = Some(Feeder::spawn(move |stop| {
            let start = Instant::now();
            let mut written = 0u64;
            let mut block = [0.0f32; 960];
            while !stop.load(Ordering::Relaxed) && !sink.is_closed() {
                for (offset, pair) in block.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                    let t = (written + offset as u64) as f32 / 48_000.0;
                    *pair = tones.map(|(hz, loud)| loud * (std::f32::consts::TAU * hz * t).sin());
                }
                written += sink.write(&block) as u64;
                let next = start + Duration::from_micros(written * 1_000_000 / 48_000);
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
        }));
        Ok(())
    }
}

/// Share sound that the system cannot capture.
pub(crate) struct NoShareAudio;

impl ShareAudioSource for NoShareAudio {
    fn again(&self) -> Box<dyn ShareAudioSource> {
        Box::new(Self)
    }

    fn start(&mut self, _sink: ShareAudioSink) -> Result<(), MediaError> {
        Err(MediaError::Unavailable("sound of an application".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pattern_carries_its_tag_and_index() {
        let size = FrameSize::new(640, 360).unwrap();
        let frame = pattern(size, 3, 1_234);
        assert_eq!(read_pattern(&frame), (3, 1_234));
        assert_eq!(psnr(&frame, &frame), f64::INFINITY);
        assert!(psnr(&frame, &pattern(size, 3, 1_235)) < 30.0);
    }
}
