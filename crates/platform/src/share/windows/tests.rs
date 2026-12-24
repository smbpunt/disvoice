//! Tests on Windows, with no graphics card or screen guaranteed (CI):
//! encoding then decoding of a test pattern by Media Foundation's software
//! codecs, at several sizes (including widths not multiples of 16),
//! and list of sources without a screen.

use std::time::Duration;

use disvoice_client_core::media::{
    ColorRange, EncodedFrame, EncoderTarget, FrameKind, FrameSize, VideoDecoder, VideoEncoder,
    VideoFrame,
};

use super::codec_skip::{ALLOW_VARIABLE, CI_VARIABLE, SkipVerdict, is_set, skip_verdict};
use super::decoder::MfDecoder;
use super::encoder::{EncoderChoice, MfEncoder, software_encoder_present};
use super::h264::{NalKind, nal_units};

/// Squares of the row that carries the frame number.
const CODE_BITS: usize = 8;

/// Test pattern: scrolling gradient, frame number as black and white squares
/// on the first band; chroma as fixed gradients (U along x, V
/// along y), to spot a shifted or misread plane.
fn pattern(size: FrameSize, index: u32) -> VideoFrame {
    let (width, height) = (size.width() as usize, size.height() as usize);
    let block = width / (CODE_BITS + 2);
    let mut data = vec![128u8; size.nv12_len()];
    let (luma, chroma) = data.split_at_mut(width * height);
    for (y, row) in luma.chunks_exact_mut(width).enumerate() {
        for (x, pixel) in row.iter_mut().enumerate() {
            *pixel = if y < block {
                let bit = x / block;
                if bit < CODE_BITS && index >> bit & 1 == 1 {
                    235
                } else {
                    16
                }
            } else {
                (32 + (x + index as usize * 8) % 192) as u8
            };
        }
    }
    for (y, row) in chroma.chunks_exact_mut(width).enumerate() {
        for (x, pair) in row.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            pair[0] = (64 + x * 128 / (width / 2)) as u8;
            pair[1] = (192 - y * 128 / (height / 2)) as u8;
        }
    }
    let timestamp = Duration::from_secs(1) * index / 30;
    VideoFrame::new(size, ColorRange::Limited, timestamp, data).unwrap()
}

fn read_index(frame: &VideoFrame) -> u32 {
    let width = frame.size().width() as usize;
    let block = width / (CODE_BITS + 2);
    let row = &frame.luma()[(block / 2) * width..][..width];
    (0..CODE_BITS).fold(0, |index, bit| {
        index | u32::from(row[bit * block + block / 2] > 128) << bit
    })
}

/// PSNR between two planes of the same length.
fn psnr(sent: &[u8], received: &[u8]) -> f64 {
    assert_eq!(sent.len(), received.len());
    let error: f64 = sent
        .iter()
        .zip(received)
        .map(|(a, b)| (f64::from(*a) - f64::from(*b)).powi(2))
        .sum();
    let mse = error / sent.len() as f64;
    if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0f64 * 255.0 / mse).log10()
    }
}

/// Chroma plane (interleaved UV) of an NV12 frame.
fn chroma(frame: &VideoFrame) -> &[u8] {
    &frame.data()[frame.luma().len()..]
}

/// Checks the Annex B of a frame: NALs present, SPS and PPS before the IDR
/// of a keyframe, no B slice (already refused by the encoder).
fn check_annex_b(frame: &EncodedFrame) {
    assert!(frame.data().starts_with(&[0, 0, 0, 1]));
    let kinds: Vec<_> = nal_units(frame.data())
        .into_iter()
        .filter_map(NalKind::of)
        .collect();
    if frame.is_keyframe() {
        let idr = kinds
            .iter()
            .position(|kind| *kind == NalKind::IdrSlice)
            .unwrap();
        assert_eq!(kinds[..2], [NalKind::Sps, NalKind::Pps], "{kinds:?}");
        assert!(idr >= 2);
        let sps = nal_units(frame.data())[0];
        assert_eq!(
            sps[1..3],
            [0x42, 0xe0],
            "profile {:02x}{:02x}",
            sps[1],
            sps[2]
        );
    } else {
        assert!(!kinds.contains(&NalKind::IdrSlice));
    }
}

/// Is the software encoder there? Absent: skip announced outside CI, failure
/// on CI unless the job sets `DISVOICE_ALLOW_CODEC_SKIP`.
fn software_codec_available() -> bool {
    match software_encoder_present() {
        Ok(true) => true,
        Ok(false) => {
            let variable = |name| std::env::var(name).ok();
            let on_ci = is_set(variable(CI_VARIABLE).as_deref());
            let allowed = is_set(variable(ALLOW_VARIABLE).as_deref());
            match skip_verdict(on_ci, allowed) {
                SkipVerdict::Skip => {
                    eprintln!("SKIPPED: Media Foundation software H.264 encoder absent");
                    false
                }
                SkipVerdict::Fail => panic!(
                    "software H.264 encoder absent on CI ({ALLOW_VARIABLE} to allow the skip)"
                ),
            }
        }
        Err(error) => panic!("Media Foundation unavailable: {error}"),
    }
}

/// Round trip at size `width` × `height`: keyframes, cropping,
/// luma and chroma quality.
fn check_round_trip(width: u32, height: u32) {
    if !software_codec_available() {
        return;
    }
    let size = FrameSize::new(width, height).unwrap();
    let (encoded, keyframes, decoded) = round_trip(size);
    assert!(encoded >= 30, "{encoded} frames encoded out of 40");
    assert!(
        keyframes >= 2,
        "{keyframes} keyframes (first and requested)"
    );
    assert!(decoded.len() >= 25, "{} frames decoded", decoded.len());
    for image in &decoded {
        assert_eq!(image.size(), size, "cropping to the SPS size");
        let index = read_index(image);
        let sent = pattern(size, index);
        let luma = psnr(sent.luma(), image.luma());
        assert!(luma > 30.0, "{size:?} frame {index}: luma {luma:.1} dB");
        let colour = psnr(chroma(&sent), chroma(image));
        assert!(
            colour > 30.0,
            "{size:?} frame {index}: chroma {colour:.1} dB"
        );
    }
}

#[test]
fn the_software_codecs_round_trip_a_test_pattern() {
    check_round_trip(640, 360);
}

#[test]
fn a_width_that_is_not_a_multiple_of_16_round_trips() {
    // 1366: width of many laptops, wider aligned buffers.
    check_round_trip(1366, 768);
}

#[test]
fn a_portrait_source_round_trips() {
    // Portrait screen 1080 × 1920 brought down to 1080p: 606 × 1080.
    check_round_trip(606, 1080);
}

/// Encodes 40 frames of the pattern (keyframe requested at the 20th) with
/// the software encoder and decodes what comes out: encoded frames, keyframes,
/// decoded frames.
fn round_trip(size: FrameSize) -> (usize, usize, Vec<VideoFrame>) {
    let mut encoder = MfEncoder::new(EncoderChoice::SoftwareOnly).unwrap();
    encoder
        .set_target(EncoderTarget {
            bitrate_kbps: 4_000,
            max_bitrate_kbps: 6_000,
            frame_rate: 30,
        })
        .unwrap();
    let mut decoder = MfDecoder::new().unwrap();
    let mut encoded = 0;
    let mut keyframes = 0;
    let mut decoded = Vec::new();
    for index in 0..40 {
        let wanted = if index == 20 {
            FrameKind::Key
        } else {
            FrameKind::Delta
        };
        let Some(frame) = encoder.encode(&pattern(size, index), wanted).unwrap() else {
            continue;
        };
        if encoded == 0 {
            assert!(
                frame.is_keyframe(),
                "the first frame returned is a keyframe"
            );
        }
        encoded += 1;
        keyframes += usize::from(frame.is_keyframe());
        check_annex_b(&frame);
        if let Some(image) = decoder.decode(frame.data()).unwrap() {
            decoded.push(image);
        }
    }
    (encoded, keyframes, decoded)
}

#[test]
fn the_decoder_asks_for_a_keyframe_before_the_first_one() {
    let mut decoder = MfDecoder::new().unwrap();
    // An ordinary slice without SPS: error, hence keyframe requested again.
    assert!(decoder.decode(&[0, 0, 0, 1, 0x41, 0x9a, 0x02]).is_err());
}

#[test]
fn listing_sources_does_not_panic_without_a_screen() {
    let sources = super::sources();
    eprintln!("{} shareable sources", sources.len());
    let drawings = super::Patient::default();
    for source in &sources {
        // Its picture neither: CI logs say what each kind gives.
        let picture = super::picture(&drawings, source.key);
        eprintln!("{:?}: {picture:?}", source.kind);
        // A screen is named by its data; a window has a title.
        if let disvoice_client_core::media::SourceTitle::Window(title) = &source.title {
            assert!(!title.is_empty());
        }
    }
    // Does not panic either, with or without Windows.Graphics.Capture.
    eprintln!("sharing: {:?}", super::support());
}
