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
use openh264::OpenH264API;
use openh264::decoder::Decoder;
use openh264::encoder::{
    BitRate, Encoder, EncoderConfig, FrameRate, FrameType, RateControlMode, UsageType,
};
use openh264::formats::{YUVSlices, YUVSource};

use super::MediaError;
use super::frame::{ColorRange, EncodedFrame, FrameKind, FrameSize, VideoFrame};
use super::pacing::EncoderTarget;
use super::traits::{
    CaptureRequest, Delivery, FrameSink, ScreenSource, ShareAudioSink, ShareAudioSource,
    VideoDecoder, VideoEncoder,
};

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
}

/// Test sound: 440 Hz on the left, 1 kHz lower on the right, in real time.
#[derive(Default)]
pub(crate) struct StereoBeep {
    feeder: Option<Feeder>,
}

impl ShareAudioSource for StereoBeep {
    fn start(&mut self, mut sink: ShareAudioSink) -> Result<(), MediaError> {
        self.feeder = Some(Feeder::spawn(move |stop| {
            let start = Instant::now();
            let mut written = 0u64;
            let mut block = [0.0f32; 960];
            while !stop.load(Ordering::Relaxed) && !sink.is_closed() {
                for (offset, pair) in block.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                    let t = (written + offset as u64) as f32 / 48_000.0;
                    pair[0] = 0.5 * (std::f32::consts::TAU * BEEP_HZ.0 * t).sin();
                    pair[1] = 0.2 * (std::f32::consts::TAU * BEEP_HZ.1 * t).sin();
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
    fn start(&mut self, _sink: ShareAudioSink) -> Result<(), MediaError> {
        Err(MediaError::Unavailable("son d'une application".into()))
    }
}

/// Test H.264 encoder (OpenH264), without B-frames.
pub(crate) struct OpenH264Encoder {
    encoder: Option<Encoder>,
    target: EncoderTarget,
    planes: Vec<u8>,
}

impl Default for OpenH264Encoder {
    fn default() -> Self {
        Self {
            encoder: None,
            target: EncoderTarget {
                bitrate_kbps: 4_000,
                max_bitrate_kbps: 6_000,
                frame_rate: 30,
            },
            planes: Vec::new(),
        }
    }
}

impl OpenH264Encoder {
    fn encoder(&mut self) -> Result<&mut Encoder, MediaError> {
        if self.encoder.is_none() {
            let config = EncoderConfig::new()
                .bitrate(BitRate::from_bps(self.target.bitrate_kbps * 1000))
                .max_frame_rate(FrameRate::from_hz(self.target.frame_rate as f32))
                .rate_control_mode(RateControlMode::Bitrate)
                .usage_type(UsageType::ScreenContentRealTime)
                .skip_frames(false);
            let encoder = Encoder::with_api_config(OpenH264API::from_source(), config)
                .map_err(MediaError::codec)?;
            self.encoder = Some(encoder);
        }
        self.encoder
            .as_mut()
            .ok_or(MediaError::Codec("encodeur absent".into()))
    }
}

impl VideoEncoder for OpenH264Encoder {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        let (width, height) = (
            frame.size().width() as usize,
            frame.size().height() as usize,
        );
        // OpenH264 reads I420: separate U and V planes.
        let mut planes = std::mem::take(&mut self.planes);
        planes.clear();
        planes.extend(frame.chroma().iter().step_by(2));
        planes.extend(frame.chroma().iter().skip(1).step_by(2));
        let (u, v) = planes.split_at(planes.len() / 2);
        let yuv = YUVSlices::new(
            (frame.luma(), u, v),
            (width, height),
            (width, width / 2, width / 2),
        );
        let encoder = self.encoder()?;
        if wanted == FrameKind::Key {
            encoder.force_intra_frame();
        }
        let encoded = encoder.encode(&yuv).map_err(MediaError::codec)?;
        let kind = encoded.frame_type();
        let data = encoded.to_vec();
        self.planes = planes;
        if matches!(kind, FrameType::Skip | FrameType::Invalid) || data.is_empty() {
            return Ok(None);
        }
        let kind = if kind == FrameType::IDR {
            FrameKind::Key
        } else {
            FrameKind::Delta
        };
        EncodedFrame::new(data, kind, frame.timestamp()).map(Some)
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        // With no API to change the bitrate live (it would need `unsafe`),
        // the test encoder is recreated: only for a real change.
        let ratio = f64::from(target.bitrate_kbps) / f64::from(self.target.bitrate_kbps.max(1));
        if target.frame_rate != self.target.frame_rate || !(0.8..1.25).contains(&ratio) {
            self.target = target;
            self.encoder = None;
        }
        Ok(())
    }
}

/// Test H.264 decoder (OpenH264).
pub(crate) struct OpenH264Decoder {
    decoder: Decoder,
}

impl OpenH264Decoder {
    pub(crate) fn new() -> Result<Self, MediaError> {
        Ok(Self {
            decoder: Decoder::new().map_err(MediaError::codec)?,
        })
    }
}

impl VideoDecoder for OpenH264Decoder {
    fn decode(&mut self, data: &[u8]) -> Result<Option<VideoFrame>, MediaError> {
        let Some(yuv) = self.decoder.decode(data).map_err(MediaError::codec)? else {
            return Ok(None);
        };
        let (width, height) = yuv.dimensions();
        let (y_stride, u_stride, v_stride) = yuv.strides();
        let size = FrameSize::new(width as u32, height as u32)?;
        let mut data = Vec::with_capacity(size.nv12_len());
        for row in yuv.y().chunks(y_stride).take(height) {
            data.extend_from_slice(&row[..width]);
        }
        let rows = yuv.u().chunks(u_stride).zip(yuv.v().chunks(v_stride));
        for (u, v) in rows.take(height / 2) {
            for (u, v) in u[..width / 2].iter().zip(&v[..width / 2]) {
                data.extend_from_slice(&[*u, *v]);
            }
        }
        VideoFrame::new(size, ColorRange::Limited, Duration::ZERO, data).map(Some)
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

    #[test]
    fn the_test_codec_round_trips_above_30_db() {
        let size = FrameSize::new(640, 360).unwrap();
        let mut encoder = OpenH264Encoder::default();
        let mut decoder = OpenH264Decoder::new().unwrap();
        let mut keyframes = 0;
        for index in 0..10 {
            let sent = pattern(size, 1, index);
            let encoded = encoder
                .encode(
                    &sent,
                    if index == 5 {
                        FrameKind::Key
                    } else {
                        FrameKind::Delta
                    },
                )
                .unwrap()
                .unwrap();
            keyframes += usize::from(encoded.is_keyframe());
            // Annex B: a start code at the head.
            assert!(encoded.data().starts_with(&[0, 0, 0, 1]));
            let decoded = decoder.decode(encoded.data()).unwrap().unwrap();
            assert_eq!(read_pattern(&decoded), (1, index));
            assert!(psnr(&sent, &decoded) > 30.0, "{}", psnr(&sent, &decoded));
        }
        // The first image and the requested one.
        assert_eq!(keyframes, 2);
    }
}
