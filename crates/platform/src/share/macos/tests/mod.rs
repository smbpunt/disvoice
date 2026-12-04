//! Encodeur puis décodeur VideoToolbox sur des images générées, sans écran
//! ni autorisation. Si la machine n'a aucun codec H.264 (machine virtuelle
//! de la CI), chaque test le dit et s'arrête : c'est le seul cas sauté.

mod recovery;

use std::time::Duration;

use disvoice_client_core::media::{
    ColorRange, EncodedFrame, EncoderTarget, FrameKind, FrameSize, VideoDecoder, VideoEncoder,
    VideoFrame,
};

use super::cf::CODEC_MISSING;
use super::decoder::VtDecoder;
use super::encoder::{self, VtEncoder};
use super::h264::{self, NAL_IDR, NAL_PPS, NAL_SPS};

/// Vrai si VideoToolbox encode le H.264 ici ; sinon le dit et rend faux.
fn video_toolbox_or_skip(size: FrameSize) -> bool {
    match encoder::probe(size) {
        Ok(()) => true,
        Err(failure) if CODEC_MISSING.contains(&failure.status) => {
            eprintln!(
                "TEST SAUTÉ : pas d'encodeur H.264 VideoToolbox sur cette machine ({failure})"
            );
            false
        }
        Err(failure) => panic!("VideoToolbox : {failure}"),
    }
}

/// Mire NV12 pleine plage : dégradé qui défile et carré qui se déplace.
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

/// Image de bruit (pseudo-aléatoire, différente à chaque index) : elle
/// coûte tout le débit qu'on lui donne.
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

/// PSNR d'un plan, en dB.
fn plane_psnr(sent: &[u8], received: &[u8]) -> f64 {
    assert_eq!(sent.len(), received.len(), "taille du plan");
    let error: f64 = sent
        .iter()
        .zip(received)
        .map(|(a, b)| (f64::from(*a) - f64::from(*b)).powi(2))
        .sum();
    let mse = error / sent.len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
}

/// Vérifie qu'une image revient à la même taille, dans la même plage, avec
/// plus de 30 dB sur la luminance et sur la chrominance.
fn assert_close(sent: &VideoFrame, received: &VideoFrame, label: &str) {
    assert_eq!(received.size(), sent.size(), "{label} : taille");
    assert_eq!(received.range(), sent.range(), "{label} : plage");
    let luma = plane_psnr(sent.luma(), received.luma());
    let chroma = plane_psnr(sent.chroma(), received.chroma());
    assert!(luma > 30.0, "{label} : luminance à {luma:.1} dB");
    assert!(chroma > 30.0, "{label} : chrominance à {chroma:.1} dB");
}

fn encode(encoder: &mut VtEncoder, frame: &VideoFrame, kind: FrameKind) -> EncodedFrame {
    encoder
        .encode(frame, kind)
        .unwrap()
        .expect("image sautée par l'encodeur")
}

/// Type de chaque tranche d'une image Annex B (0 = P, 1 = B, 2 = I…).
fn slice_types(data: &[u8]) -> Vec<u32> {
    h264::annex_b_nals(data)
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

/// Encode puis décode `count` images de la mire à cette taille.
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
            .expect("image décodée");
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
    // 1670 (Retina 16 pouces ramené en 1080p) et une petite source impaire
    // ramenée au pair : les tampons du système ont un pas plus large.
    let small = super::capture::output_size((99, 67), FrameSize::FULL_HD).unwrap();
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
            let types: Vec<_> = h264::annex_b_nals(encoded.data())
                .into_iter()
                .filter_map(h264::nal_type)
                .collect();
            // SPS et PPS d'abord ; un SEI peut précéder l'IDR.
            assert_eq!(types[..2], [NAL_SPS, NAL_PPS], "{types:?}");
            assert!(types.contains(&NAL_IDR), "{types:?}");
            let sps = h264::annex_b_nals(encoded.data())[0];
            // Constrained Baseline : profil 66 (0x42), contrainte 1 posée.
            assert_eq!(sps[1], 0x42, "profil");
            assert_ne!(sps[2] & 0x40, 0, "constraint_set1");
            // Un spectateur qui arrive décode à partir d'elle.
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
        assert_eq!(encoded.timestamp(), frame.timestamp(), "image {index}");
        let types = slice_types(encoded.data());
        assert!(!types.is_empty());
        assert!(
            !types.contains(&1),
            "tranche B dans l'image {index} : {types:?}"
        );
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
        // Les 20 dernières, une fois la régulation installée.
        let tail = &sizes[sizes.len().saturating_sub(20)..];
        tail.iter().sum::<usize>() / tail.len().max(1)
    };
    let high = average(&mut encoder, 4_000, 0);
    let low = average(&mut encoder, 400, 60);
    // 400 kbit/s à 30 images par seconde : 1 667 octets par image visés.
    assert!(low < 2 * 1_667, "{low} octets par image à 400 kbit/s");
    assert!(low * 3 < high, "{high} octets puis {low} octets par image");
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
        "avant toute image clé"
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
