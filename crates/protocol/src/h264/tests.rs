//! True parameter sets of the encoders of Disvoice, then hostile ones.

use super::*;

/// NAL, size shown, size coded.
type TrueSps = (&'static [u8], (u32, u32), (u32, u32));

/// SPS written by VideoToolbox (macOS) and by OpenH264, with their sizes.
const TRUE_SPS: [TrueSps; 5] = [
    (
        &[
            0x27, 0x42, 0xc0, 0x28, 0xab, 0x40, 0x3c, 0x01, 0x13, 0xf2, 0xcd, 0xc0, 0x80, 0x80,
            0x80, 0x80,
        ],
        (1920, 1080),
        (1920, 1088),
    ),
    (
        &[
            0x27, 0x42, 0xc0, 0x32, 0xab, 0x40, 0x14, 0x00, 0x5a, 0xd3, 0x70, 0x20, 0x20, 0x20,
            0x20,
        ],
        (2560, 1440),
        (2560, 1440),
    ),
    (
        &[
            0x27, 0x42, 0xc0, 0x1f, 0xab, 0x40, 0x6c, 0x1e, 0xf3, 0x73, 0x70, 0x20, 0x20, 0x20,
            0x20,
        ],
        (854, 480),
        (864, 480),
    ),
    (
        &[
            0x67, 0x42, 0xc0, 0x28, 0x8c, 0x68, 0x07, 0x80, 0x22, 0x7e, 0x58, 0x07, 0x84, 0x42,
            0x35,
        ],
        (1920, 1080),
        (1920, 1088),
    ),
    (
        &[
            0x67, 0x42, 0xc0, 0x1f, 0x8c, 0x68, 0x0f, 0x01, 0x17, 0xee, 0x01, 0xe1, 0x10, 0x8d,
            0x40,
        ],
        (960, 540),
        (960, 544),
    ),
];

#[test]
fn true_sps_give_their_size() {
    for (nal, shown, coded) in TRUE_SPS {
        assert_eq!(
            Sps::read(nal),
            Some(Sps {
                id: 0,
                shown,
                coded
            })
        );
    }
}

/// F474: the fake pictures of the tests and of the load test carry a true
/// size.
#[test]
fn fake_pictures_announce_their_size() {
    for shown in [(1920, 1080), (1280, 720), (2, 2), (854, 480), (4096, 4096)] {
        let coded = |side: u32| side.div_ceil(16) * 16;
        let head = fake_picture_head(Some(shown));
        let nals = nal_units(&head);
        let kinds: Vec<_> = nals.iter().filter_map(|nal| NalKind::of(nal)).collect();
        assert_eq!(kinds, [NalKind::Sps, NalKind::Pps, NalKind::IdrSlice]);
        let coded = (coded(shown.0), coded(shown.1));
        assert_eq!(
            Sps::read(nals[0]),
            Some(Sps {
                id: 0,
                shown,
                coded
            })
        );
        assert_eq!(Pps::read(nals[1]), Some(Pps { id: 0, sps: 0 }));
        let slice = SliceStart::read(nals[2]).unwrap();
        assert_eq!((slice.first_macroblock, slice.pps), (0, 0));
        assert!(!slice.is_b());
    }
    let head = fake_picture_head(None);
    let nals = nal_units(&head);
    assert_eq!(nals.len(), 1);
    assert_eq!(NalKind::of(nals[0]), Some(NalKind::Slice));
    assert!(!SliceStart::read(nals[0]).unwrap().is_b());
}

#[test]
fn units_are_split_on_short_and_long_start_codes() {
    let data = [
        9, 0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 0, 0, 2, 4, 0, 0,
    ];
    let nals = nal_units(&data);
    let expected = [&[0x67, 1, 2][..], &[0x68, 3], &[0x65, 0, 0, 2, 4]];
    assert_eq!(nals, expected);
    assert!(nal_units(&[1, 2, 3]).is_empty());
    assert!(nal_units(&[0, 0]).is_empty());
    assert!(nal_units(&[0, 0, 1, 0, 0, 0, 1]).is_empty());
}

#[test]
fn escape_bytes_are_removed_before_reading() {
    assert_eq!(unescape(&[0, 0, 3, 1, 0, 0, 3]), [0, 0, 1, 0, 0]);
}

/// SPS of the Baseline profile whose fields are these, all written in
/// Exp-Golomb but the last ones, of one bit each.
fn sps_of(fields: &[u32], flags: &[u32]) -> Vec<u8> {
    let mut bits = String::new();
    for value in fields {
        let coded = u64::from(*value) + 1;
        let length = 64 - coded.leading_zeros() as usize;
        bits.push_str(&format!("{coded:0>width$b}", width = 2 * length - 1));
    }
    for flag in flags {
        bits.push_str(&flag.to_string());
    }
    bits.push('1');
    while !bits.len().is_multiple_of(8) {
        bits.push('0');
    }
    let bytes = bits.as_bytes().chunks(8);
    let bytes = bytes.map(|byte| u8::from_str_radix(std::str::from_utf8(byte).unwrap(), 2));
    let mut nal = vec![0x67, 66, 0xe0, 31];
    nal.extend(bytes.map(Result::unwrap));
    nal
}

/// Absurd announcements are refused rather than believed, wrapped around or
/// computed at length.
#[test]
fn absurd_sps_are_unreadable() {
    // Identifier, frame numbers, picture order 2, references; then the gaps
    // flag shifts the sizes: written as a `ue` of 0, which is one bit set.
    let sized = |width: u32, height: u32| sps_of(&[0, 0, 2, 1, 0, width, height], &[1, 1, 0, 0]);
    assert_eq!(Sps::read(&sized(1, 1)).unwrap().shown, (32, 32));
    for (width, height) in [(1 << 28, 1), (1, 1 << 28), (u32::MAX - 1, u32::MAX - 1)] {
        assert_eq!(Sps::read(&sized(width, height)), None, "{width} {height}");
    }
    let widest = Sps::read(&sized((1 << 28) - 2, 0)).unwrap();
    assert_eq!(widest.coded, (u32::MAX - 15, 16));
    // Identifier out of range, unknown picture order, endless cycle.
    assert_eq!(
        Sps::read(&sps_of(&[32, 0, 2, 1, 0, 1, 1], &[1, 1, 0])),
        None
    );
    assert_eq!(Sps::read(&sps_of(&[0, 0, 3, 1, 0, 1, 1], &[1, 1, 0])), None);
    let cycle = sps_of(&[0, 0, 1, 0, 0, 0, u32::MAX - 1], &[1; 64]);
    assert_eq!(Sps::read(&cycle), None);
}

/// Same bytes at each run.
fn noise(seed: u64, length: usize) -> Vec<u8> {
    let mut state = seed;
    let next = |_| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 56) as u8
    };
    (0..length).map(next).collect()
}

fn read_everything(data: &[u8]) {
    let nals = nal_units(data);
    for nal in nals.into_iter().chain([data]) {
        let _ = NalKind::of(nal);
        if let Some(sps) = Sps::read(nal) {
            assert!(sps.shown.0 <= sps.coded.0 && sps.shown.1 <= sps.coded.1);
        }
        let _ = Pps::read(nal);
        let _ = SliceStart::read(nal);
    }
}

/// F474: whatever the bytes, the reader neither panics nor reads out of
/// bounds; cut anywhere before its size, an SPS is unreadable.
#[test]
fn hostile_bytes_are_read_without_panic() {
    for (nal, ..) in TRUE_SPS {
        assert!((0..8).all(|cut| Sps::read(&nal[..cut]).is_none()));
        for cut in 0..nal.len() {
            read_everything(&nal[..cut]);
        }
        for position in 0..nal.len() * 8 {
            let mut flipped = nal.to_vec();
            flipped[position / 8] ^= 1 << (position % 8);
            read_everything(&flipped);
        }
    }
    for seed in 0..5_000u64 {
        let mut data = noise(seed, (seed as usize * 7) % 200);
        // Zeros give long Exp-Golomb prefixes and start codes.
        for byte in data.iter_mut().step_by(1 + seed as usize % 5) {
            *byte &= 1;
        }
        data.splice(0..0, [0, 0, 1, 0x67, if seed % 2 == 0 { 66 } else { 100 }]);
        read_everything(&data);
    }
    // An SPS that never says its size is not read to the end.
    let endless = [&[0x67, 66, 0xe0, 31][..], &vec![0x55; 1 << 20]].concat();
    read_everything(&endless);
}
