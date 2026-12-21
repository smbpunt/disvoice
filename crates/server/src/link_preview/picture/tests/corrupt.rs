//! F414: corrupt, truncated and mutated files give an ordinary failure,
//! never a panic; a mutated file that still decodes gives pictures within
//! the sizes of F388 (choice P4).

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::super::test_pictures::{png_chunk, samples};
use super::*;
use crate::link_preview::test_random::Xorshift;

/// Ten broken copies of `sample`: five cut short in the middle, one cut
/// `last` bytes before its end, four corrupt.
fn broken(sample: &[u8], last: usize, corrupt: [Vec<u8>; 4]) -> Vec<Vec<u8>> {
    let mut lot: Vec<Vec<u8>> = (3..8)
        .map(|ninths| sample[..sample.len() * ninths / 9].to_vec())
        .collect();
    lot.push(sample[..sample.len() - last].to_vec());
    lot.extend(corrupt);
    lot
}

fn with(sample: &[u8], at: usize, bytes: &[u8]) -> Vec<u8> {
    let mut out = sample.to_vec();
    out[at..at + bytes.len()].copy_from_slice(bytes);
    out
}

/// PNG: header CRC wrong, pixel data altered (zlib check), colour type
/// unknown and width zero (CRC right).
fn corrupt_png(png: &[u8]) -> [Vec<u8>; 4] {
    let rewritten = |at: usize, value: &[u8]| {
        let mut header = png[16..29].to_vec();
        header[at..at + value.len()].copy_from_slice(value);
        let mut out = png[..8].to_vec();
        out.extend(png_chunk(b"IHDR", &header));
        out.extend_from_slice(&png[33..]);
        out
    };
    let data = png.windows(4).position(|kind| kind == b"IDAT").unwrap() + 4;
    [
        with(png, 29, &[0xDE, 0xAD]),
        with(png, data + 20, &[0x55, 0xAA, 0x55, 0xAA]),
        rewritten(9, &[7]),
        rewritten(0, &[0, 0, 0, 0]),
    ]
}

/// JPEG: frame header with zero sides, a scan of an unknown component,
/// precision of 3 bits, no start marker.
fn corrupt_jpeg(jpeg: &[u8]) -> [Vec<u8>; 4] {
    let marker = |code: u8| {
        jpeg.windows(2)
            .position(|pair| pair == [0xFF, code])
            .unwrap()
    };
    let frame = marker(0xC0);
    let scan = marker(0xDA);
    [
        with(jpeg, frame + 5, &[0, 0, 0, 0]),
        with(jpeg, scan + 5, &[0x77]),
        with(jpeg, frame + 4, &[3]),
        with(jpeg, 0, &[0xFF, 0xD9]),
    ]
}

/// WebP: lossless signature wrong, version bits set, width announced far
/// beyond its data, chunk kind unknown.
fn corrupt_webp(webp: &[u8]) -> [Vec<u8>; 4] {
    assert_eq!(&webp[12..16], b"VP8L");
    [
        with(webp, 20, &[0x2E]),
        with(webp, 24, &[webp[24] | 0xE0]),
        with(webp, 21, &[0xFF, webp[22] | 0x3F]),
        with(webp, 12, b"VP9L"),
    ]
}

/// Bytes of the palette a GIF's screen or frame flags announce.
fn palette_bytes(flags: u8) -> usize {
    if flags & 0x80 == 0 {
        0
    } else {
        3 << ((flags & 7) + 1)
    }
}

/// Place of the first frame's descriptor of a GIF, after its screen, its
/// palette and its extensions.
fn gif_descriptor(gif: &[u8]) -> usize {
    let mut at = 13 + palette_bytes(gif[10]);
    while gif[at] == 0x21 {
        at += 2;
        while gif[at] != 0 {
            at += usize::from(gif[at]) + 1;
        }
        at += 1;
    }
    assert_eq!(gif[at], 0x2C);
    at
}

/// GIF: frame of zero width, LZW code size out of range, unknown block,
/// zero screen.
fn corrupt_gif(gif: &[u8]) -> [Vec<u8>; 4] {
    let descriptor = gif_descriptor(gif);
    let palette = palette_bytes(gif[descriptor + 9]);
    [
        with(gif, descriptor + 5, &[0, 0]),
        with(gif, descriptor + 10 + palette, &[0x0F]),
        with(gif, descriptor, &[0x99]),
        with(gif, 6, &[0, 0, 0, 0]),
    ]
}

/// F414: forty corrupt or truncated pictures, ten a format, give forty
/// errors. Choice P4: a JPEG without its end marker and a GIF cut after
/// the pixels of its first frame, before the end of its data, are among
/// them (their decoders would fill in or ignore what is missing).
#[test]
fn forty_corrupt_or_truncated_pictures_give_forty_errors() {
    let [png, jpeg, webp, gif] = samples();
    let lots = [
        (
            png.0,
            broken(&png.1, png.1.len() * 7 / 9, corrupt_png(&png.1)),
        ),
        (jpeg.0, broken(&jpeg.1, 1, corrupt_jpeg(&jpeg.1))),
        (
            webp.0,
            broken(&webp.1, webp.1.len() * 7 / 9, corrupt_webp(&webp.1)),
        ),
        (gif.0, broken(&gif.1, 2, corrupt_gif(&gif.1))),
    ];
    let mut errors = 0;
    for (format, lot) in &lots {
        assert_eq!(lot.len(), 10);
        for (index, bytes) in lot.iter().enumerate() {
            let result = run(bytes, Usage::DirectLink);
            assert!(result.is_err(), "{format} #{index}: {result:?}");
            errors += 1;
        }
    }
    assert_eq!(errors, 40);
    for (format, sample) in [png, jpeg, webp, gif] {
        assert!(run(&sample, Usage::DirectLink).is_ok(), "{format} whole");
    }
}

/// Number of mutated files, spread over the four formats.
const MUTATIONS: usize = 10_000;

/// F414, choice P4: 10,000 files with mutated bytes (one to eight bytes
/// changed, one in ten also cut) cause no panic; each gives an error or
/// pictures within the sizes of F388.
#[test]
fn mutated_pictures_never_panic_and_stay_within_their_sizes() {
    let samples = samples();
    let mut random = Xorshift(0x9E37_79B9_7F4A_7C15);
    let (mut decoded, mut panics) = (0, Vec::new());
    for index in 0..MUTATIONS {
        let (format, sample) = &samples[index % samples.len()];
        let mut bytes = sample.clone();
        for _ in 0..=random.below(8) {
            let at = random.below(bytes.len());
            bytes[at] = random.next() as u8;
        }
        if random.below(10) == 0 {
            bytes.truncate(random.below(bytes.len()) + 1);
        }
        match catch_unwind(AssertUnwindSafe(|| run(&bytes, Usage::DirectLink))) {
            Ok(Ok(output)) => {
                assert!(within_f388(&output), "{format} #{index}: {output:?}");
                decoded += 1;
            }
            Ok(Err(_)) => {}
            Err(_) => panics.push((format, index)),
        }
    }
    assert_eq!(panics, Vec::new());
    // Some mutations leave a valid picture, many do not.
    assert!(decoded > 0 && decoded < MUTATIONS, "{decoded} decoded");
}
