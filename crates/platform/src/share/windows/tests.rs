//! Tests sous Windows, sans carte graphique ni écran garantis (CI) :
//! encodage puis décodage d'une mire par les codecs logiciels de Media
//! Foundation, et liste des sources sans écran.

use std::time::Duration;

use disvoice_client_core::media::{
    ColorRange, EncodedFrame, EncoderTarget, FrameKind, FrameSize, VideoDecoder, VideoEncoder,
    VideoFrame,
};

use super::decoder::MfDecoder;
use super::encoder::{EncoderChoice, MfEncoder, software_encoder_present};
use super::h264::{NalKind, nal_units};

/// Carrés de la rangée qui porte le numéro de l'image.
const CODE_BITS: usize = 8;

/// Mire : dégradé qui défile, numéro de l'image en carrés noirs et blancs
/// sur la première bande.
fn pattern(size: FrameSize, index: u32) -> VideoFrame {
    let (width, height) = (size.width() as usize, size.height() as usize);
    let block = width / (CODE_BITS + 2);
    let mut data = vec![128u8; size.nv12_len()];
    for (y, row) in data[..width * height].chunks_exact_mut(width).enumerate() {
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

fn psnr(sent: &VideoFrame, received: &VideoFrame) -> f64 {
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

#[test]
fn the_software_codecs_round_trip_a_test_pattern() {
    match software_encoder_present() {
        Ok(true) => {}
        Ok(false) => {
            // Saut explicite : Windows Server sans le composant « Media
            // Foundation », ou édition N sans le pack multimédia.
            eprintln!("SAUT : encodeur H.264 logiciel de Media Foundation absent de cette machine");
            return;
        }
        Err(error) => panic!("Media Foundation indisponible : {error}"),
    }
    let size = FrameSize::new(640, 360).unwrap();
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
        let quality = psnr(&sent, image);
        assert!(quality > 30.0, "image {index} : {quality:.1} dB");
    }
}

/// Encode 40 images de la mire (image clé demandée à la 20ᵉ) avec
/// l'encodeur logiciel et décode ce qui sort : images encodées, images
/// clés, images décodées.
fn round_trip(size: FrameSize) -> (usize, usize, Vec<VideoFrame>) {
    let mut encoder = MfEncoder::new(EncoderChoice::SoftwareOnly).unwrap();
    encoder
        .set_target(EncoderTarget {
            bitrate_kbps: 2_000,
            max_bitrate_kbps: 3_000,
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
        assert!(!source.title.is_empty());
    }
    // Ne panique pas non plus, avec ou sans Windows.Graphics.Capture.
    eprintln!("partage : {:?}", super::support());
}
