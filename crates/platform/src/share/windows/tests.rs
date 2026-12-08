//! Tests sous Windows, sans carte graphique ni écran garantis (CI) :
//! encodage puis décodage d'une mire par les codecs logiciels de Media
//! Foundation, à plusieurs tailles (dont des largeurs non multiples de 16),
//! et liste des sources sans écran.

use std::time::Duration;

use disvoice_client_core::media::{
    ColorRange, EncodedFrame, EncoderTarget, FrameKind, FrameSize, VideoDecoder, VideoEncoder,
    VideoFrame,
};

use super::codec_skip::{ALLOW_VARIABLE, CI_VARIABLE, SkipVerdict, is_set, skip_verdict};
use super::decoder::MfDecoder;
use super::encoder::{EncoderChoice, MfEncoder, software_encoder_present};
use super::h264::{NalKind, nal_units};

/// Carrés de la rangée qui porte le numéro de l'image.
const CODE_BITS: usize = 8;

/// Mire : dégradé qui défile, numéro de l'image en carrés noirs et blancs
/// sur la première bande ; chrominance en dégradés fixes (U selon x, V
/// selon y), pour voir un plan décalé ou mal lu.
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

/// PSNR entre deux plans de même longueur.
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

/// Plan de chrominance (UV entrelacés) d'une image NV12.
fn chroma(frame: &VideoFrame) -> &[u8] {
    &frame.data()[frame.luma().len()..]
}

/// Vérifie l'Annex B d'une image : NAL présentes, SPS et PPS devant l'IDR
/// d'une image clé, aucune tranche B (déjà refusée par l'encodeur).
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
            "profil {:02x}{:02x}",
            sps[1],
            sps[2]
        );
    } else {
        assert!(!kinds.contains(&NalKind::IdrSlice));
    }
}

/// L'encodeur logiciel est-il là ? Absent : saut annoncé hors CI, échec
/// en CI sauf si le job pose `DISVOICE_ALLOW_CODEC_SKIP`.
fn software_codec_available() -> bool {
    match software_encoder_present() {
        Ok(true) => true,
        Ok(false) => {
            let variable = |name| std::env::var(name).ok();
            let on_ci = is_set(variable(CI_VARIABLE).as_deref());
            let allowed = is_set(variable(ALLOW_VARIABLE).as_deref());
            match skip_verdict(on_ci, allowed) {
                SkipVerdict::Skip => {
                    eprintln!("SAUT : encodeur H.264 logiciel de Media Foundation absent");
                    false
                }
                SkipVerdict::Fail => panic!(
                    "encodeur H.264 logiciel absent en CI ({ALLOW_VARIABLE} pour autoriser le saut)"
                ),
            }
        }
        Err(error) => panic!("Media Foundation indisponible : {error}"),
    }
}

/// Aller-retour à la taille `width` × `height` : images clés, recadrage,
/// qualité de la luminance et de la chrominance.
fn check_round_trip(width: u32, height: u32) {
    if !software_codec_available() {
        return;
    }
    let size = FrameSize::new(width, height).unwrap();
    let (encoded, keyframes, decoded) = round_trip(size);
    assert!(encoded >= 30, "{encoded} images encodées sur 40");
    assert!(
        keyframes >= 2,
        "{keyframes} images clés (première et demandée)"
    );
    assert!(decoded.len() >= 25, "{} images décodées", decoded.len());
    for image in &decoded {
        assert_eq!(image.size(), size, "recadrage à la taille du SPS");
        let index = read_index(image);
        let sent = pattern(size, index);
        let luma = psnr(sent.luma(), image.luma());
        assert!(
            luma > 30.0,
            "{size:?} image {index} : luminance {luma:.1} dB"
        );
        let colour = psnr(chroma(&sent), chroma(image));
        assert!(
            colour > 30.0,
            "{size:?} image {index} : chrominance {colour:.1} dB"
        );
    }
}

#[test]
fn the_software_codecs_round_trip_a_test_pattern() {
    check_round_trip(640, 360);
}

#[test]
fn a_width_that_is_not_a_multiple_of_16_round_trips() {
    // 1366 : largeur de nombreux portables, tampons alignés plus larges.
    check_round_trip(1366, 768);
}

#[test]
fn a_portrait_source_round_trips() {
    // Écran portrait 1080 × 1920 ramené en 1080p : 606 × 1080.
    check_round_trip(606, 1080);
}

/// Encode 40 images de la mire (image clé demandée à la 20ᵉ) avec
/// l'encodeur logiciel et décode ce qui sort : images encodées, images
/// clés, images décodées.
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
                "la première image rendue est une image clé"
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
    // Une tranche ordinaire sans SPS : erreur, donc image clé redemandée.
    assert!(decoder.decode(&[0, 0, 0, 1, 0x41, 0x9a, 0x02]).is_err());
}

#[test]
fn listing_sources_does_not_panic_without_a_screen() {
    let sources = super::sources();
    eprintln!("{} sources partageables", sources.len());
    for source in &sources {
        // Un écran est nommé par ses données ; une fenêtre a un titre.
        if let disvoice_client_core::media::SourceTitle::Window(title) = &source.title {
            assert!(!title.is_empty());
        }
    }
    // Ne panique pas non plus, avec ou sans Windows.Graphics.Capture.
    eprintln!("partage : {:?}", super::support());
}
