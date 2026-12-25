//! VideoToolbox encoder then decoder on generated frames, without a screen
//! or permission. If the machine has no H.264 codec (CI virtual
//! machine), each test says so and stops: it is the only skipped case.

mod recovery;

use std::time::Duration;

use disvoice_client_core::media::{
    ColorRange, EncodedFrame, EncoderTarget, FrameKind, FrameSize, VideoDecoder, VideoEncoder,
    VideoFrame,
};

use disvoice_protocol::h264::{Sps, nal_units};

use super::cf::CODEC_MISSING;
use super::decoder::VtDecoder;
use super::encoder::{self, VtEncoder};
use super::h264::{self, NAL_IDR, NAL_PPS, NAL_SPS};

/// True if VideoToolbox encodes H.264 here; otherwise says so and returns false.
fn video_toolbox_or_skip(size: FrameSize) -> bool {
    match encoder::probe(size) {
        Ok(()) => true,
        Err(failure) if CODEC_MISSING.contains(&failure.status) => {
            eprintln!("TEST SKIPPED: no VideoToolbox H.264 encoder on this machine ({failure})");
            false
        }
        Err(failure) => panic!("VideoToolbox : {failure}"),
    }
}

/// Full-range NV12 test pattern: scrolling gradient and moving square.
fn pattern(size: FrameSize, index: u32) -> VideoFrame {
    let (width, height) = (size.width() as usize, size.height() as usize);
    let mut data = vec![128u8; size.nv12_len()];
    let (luma, chroma) = data.split_at_mut(width * height);
    let shift = index as usize * 6;
    let square = (index as usize * 8 % (width - 64), height / 3);
    for (y, row) in luma.chunks_exact_mut(width).enumerate() {
        for (x, pixel) in row.iter_mut().enumerate() {
            let inside =
                (square.0..square.0 + 64).contains(&x) && (square.1..square.1 + 64).contains(&y);
            *pixel = if inside {
                235
            } else {
                (30 + ((x + shift) * 160 / width + y * 50 / height) % 190) as u8
            };
        }
    }
    for (y, row) in chroma.chunks_exact_mut(width).enumerate() {
        for (x, pair) in row.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            pair[0] = (90 + x * 2 * 70 / width) as u8;
            pair[1] = (170 - y * 2 * 70 / height) as u8;
        }
    }
    let timestamp = Duration::from_secs(1) * index / 30;
    VideoFrame::new(size, ColorRange::Full, timestamp, data).unwrap()
}

/// Noise frame (pseudo-random, different at each index): it
/// costs all the bitrate given to it.
fn noise(size: FrameSize, index: u32) -> VideoFrame {
    let base = pattern(size, index);
    let mut state = 0x9e37_79b9_u32 ^ index.wrapping_mul(0x85eb_ca6b);
    let data = base
        .data()
        .iter()
        .map(|&value| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            value.saturating_add((state >> 27) as u8)
        })
        .collect();
    VideoFrame::new(size, ColorRange::Full, base.timestamp(), data).unwrap()
}

/// PSNR of a plane, in dB.
fn plane_psnr(sent: &[u8], received: &[u8]) -> f64 {
    assert_eq!(sent.len(), received.len(), "plane size");
    let error: f64 = sent
        .iter()
        .zip(received)
        .map(|(a, b)| (f64::from(*a) - f64::from(*b)).powi(2))
        .sum();
    let mse = error / sent.len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
}

/// Checks that a frame comes back at the same size, in the same range, with
/// more than 30 dB on luma and on chroma.
fn assert_close(sent: &VideoFrame, received: &VideoFrame, label: &str) {
    assert_eq!(received.size(), sent.size(), "{label}: size");
    assert_eq!(received.range(), sent.range(), "{label}: range");
    let luma = plane_psnr(sent.luma(), received.luma());
    let chroma = plane_psnr(sent.chroma(), received.chroma());
    assert!(luma > 30.0, "{label}: luma at {luma:.1} dB");
    assert!(chroma > 30.0, "{label}: chroma at {chroma:.1} dB");
}

fn encode(encoder: &mut VtEncoder, frame: &VideoFrame, kind: FrameKind) -> EncodedFrame {
    encoder
        .encode(frame, kind)
        .unwrap()
        .expect("frame skipped by the encoder")
}

/// Type of each slice of an Annex B frame (0 = P, 1 = B, 2 = I…).
fn slice_types(data: &[u8]) -> Vec<u32> {
    nal_units(data)
        .into_iter()
        .filter(|nal| matches!(h264::nal_type(nal), Some(1 | NAL_IDR)))
        .map(|nal| {
            let mut bits = nal[1..]
                .iter()
                .flat_map(|byte| (0..8).rev().map(move |i| byte >> i & 1));
            let mut exp_golomb = || {
                let zeros = bits.by_ref().take_while(|bit| *bit == 0).count() as u32;
                let rest = (0..zeros).fold(0u32, |value, _| {
                    value << 1 | u32::from(bits.next().unwrap())
                });
                (1u32 << zeros) - 1 + rest
            };
            let _first_macroblock = exp_golomb();
            exp_golomb() % 5
        })
        .collect()
}

/// Encodes then decodes `count` frames of the pattern at this size.
fn round_trip(size: FrameSize, count: u32) {
    let mut encoder = VtEncoder::new();
    let mut decoder = VtDecoder::new();
    for index in 0..count {
        let sent = pattern(size, index);
        let encoded = encode(&mut encoder, &sent, FrameKind::Delta);
        assert!(encoded.data().starts_with(&[0, 0, 0, 1]), "Annex B");
        let decoded = decoder
            .decode(encoded.data())
            .unwrap()
            .expect("decoded frame");
        assert_close(&sent, &decoded, &format!("{size:?}, image {index}"));
    }
}

#[test]
fn a_1080p_pattern_round_trips_above_30_db() {
    let size = FrameSize::FULL_HD;
    if !video_toolbox_or_skip(size) {
        return;
    }
    round_trip(size, 30);
}

#[test]
fn widths_whose_row_stride_is_padded_round_trip() {
    // Two widths that are no multiple of 16, one of them of a small odd source
    // brought down to even: the system buffers have a wider stride.
    let small = super::super::output_size::output_size((99, 67), FrameSize::FULL_HD).unwrap();
    assert_eq!(small, FrameSize::new(98, 66).unwrap());
    for size in [FrameSize::new(1670, 1080).unwrap(), small] {
        if !video_toolbox_or_skip(size) {
            return;
        }
        round_trip(size, 5);
    }
}

#[test]
fn keyframes_come_on_demand_with_their_parameter_sets() {
    let size = FrameSize::new(640, 360).unwrap();
    if !video_toolbox_or_skip(size) {
        return;
    }
    let mut encoder = VtEncoder::new();
    let mut decoder = VtDecoder::new();
    let mut keyframes = Vec::new();
    for index in 0..45 {
        let wanted = if index == 7 {
            FrameKind::Key
        } else {
            FrameKind::Delta
        };
        let encoded = encode(&mut encoder, &pattern(size, index), wanted);
        if encoded.is_keyframe() {
            keyframes.push(index);
            let types: Vec<_> = nal_units(encoded.data())
                .into_iter()
                .filter_map(h264::nal_type)
                .collect();
            // SPS and PPS first; an SEI may precede the IDR.
            assert_eq!(types[..2], [NAL_SPS, NAL_PPS], "{types:?}");
            assert!(types.contains(&NAL_IDR), "{types:?}");
            let sps = nal_units(encoded.data())[0];
            let read = Sps::read(sps).unwrap();
            assert_eq!(read.shown, (size.width(), size.height()));
            // Constrained Baseline: profile 66 (0x42), constraint 1 set.
            assert_eq!(sps[1], 0x42, "profile");
            assert_ne!(sps[2] & 0x40, 0, "constraint_set1");
            // An arriving viewer decodes starting from it.
            let mut late = VtDecoder::new();
            assert!(late.decode(encoded.data()).unwrap().is_some());
        }
        assert!(decoder.decode(encoded.data()).unwrap().is_some());
    }
    assert_eq!(keyframes, [0, 7]);
}

#[test]
fn frames_come_out_in_input_order_without_b_frames() {
    let size = FrameSize::new(640, 360).unwrap();
    if !video_toolbox_or_skip(size) {
        return;
    }
    let mut encoder = VtEncoder::new();
    for index in 0..40 {
        let frame = pattern(size, index);
        let encoded = encode(&mut encoder, &frame, FrameKind::Delta);
        assert_eq!(encoded.timestamp(), frame.timestamp(), "frame {index}");
        let types = slice_types(encoded.data());
        assert!(!types.is_empty());
        assert!(!types.contains(&1), "B slice in frame {index}: {types:?}");
    }
}

#[test]
fn a_lower_bitrate_shrinks_the_frames() {
    let size = FrameSize::new(640, 360).unwrap();
    if !video_toolbox_or_skip(size) {
        return;
    }
    let mut encoder = VtEncoder::new();
    let average = |encoder: &mut VtEncoder, bitrate_kbps: u32, from: u32| {
        encoder
            .set_target(EncoderTarget {
                bitrate_kbps,
                max_bitrate_kbps: bitrate_kbps * 3 / 2,
                frame_rate: 30,
            })
            .unwrap();
        let sizes: Vec<usize> = (from..from + 60)
            .filter_map(|index| {
                encoder
                    .encode(&noise(size, index), FrameKind::Delta)
                    .unwrap()
            })
            .map(|encoded| encoded.data().len())
            .collect();
        // The last 20, once regulation has settled.
        let tail = &sizes[sizes.len().saturating_sub(20)..];
        tail.iter().sum::<usize>() / tail.len().max(1)
    };
    let high = average(&mut encoder, 4_000, 0);
    let low = average(&mut encoder, 400, 60);
    // 400 kbit/s at 30 frames per second: 1,667 bytes per frame targeted.
    assert!(low < 2 * 1_667, "{low} bytes per frame at 400 kbit/s");
    assert!(low * 3 < high, "{high} bytes then {low} bytes per frame");
}

#[test]
fn a_new_size_starts_with_a_keyframe_and_limited_range_is_kept() {
    let small = FrameSize::new(320, 180).unwrap();
    if !video_toolbox_or_skip(small) {
        return;
    }
    let mut encoder = VtEncoder::new();
    let mut decoder = VtDecoder::new();
    assert!(
        decoder.decode(&[0, 0, 0, 1, 0x41, 0x9a]).is_err(),
        "before any keyframe"
    );
    let first = encode(&mut encoder, &pattern(small, 0), FrameKind::Delta);
    assert!(first.is_keyframe());
    decoder.decode(first.data()).unwrap();
    let large = FrameSize::new(640, 360).unwrap();
    let full = pattern(large, 1);
    let limited = VideoFrame::new(
        large,
        ColorRange::Limited,
        full.timestamp(),
        full.data().to_vec(),
    )
    .unwrap();
    let resized = encode(&mut encoder, &limited, FrameKind::Delta);
    assert!(resized.is_keyframe());
    let decoded = decoder.decode(resized.data()).unwrap().unwrap();
    assert_eq!(decoded.size(), large);
    assert_eq!(decoded.range(), ColorRange::Limited);
}

#[test]
fn timestamps_given_to_the_encoder_always_grow() {
    let ms = Duration::from_millis;
    assert_eq!(encoder::next_pts(None, ms(0)), ms(0));
    assert_eq!(encoder::next_pts(Some(ms(10)), ms(20)), ms(20));
    assert_eq!(
        encoder::next_pts(Some(ms(10)), ms(10)),
        ms(10) + Duration::from_micros(1)
    );
    assert_eq!(
        encoder::next_pts(Some(ms(10)), ms(5)),
        ms(10) + Duration::from_micros(1)
    );
}
