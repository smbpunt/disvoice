//! F547: the duration of an Opus packet, read from its first bytes.

use std::time::Duration;

use crate::opus_duration;

/// Durations of a frame, in microseconds, copied from table 2 of RFC 6716:
/// one line per configuration, 0 to 31.
const FRAME_US: [u64; 32] = [
    // SILK: narrowband, mediumband, wideband.
    10_000, 20_000, 40_000, 60_000, //
    10_000, 20_000, 40_000, 60_000, //
    10_000, 20_000, 40_000, 60_000, //
    // Hybrid: super-wideband, fullband.
    10_000, 20_000, //
    10_000, 20_000, //
    // CELT: narrowband, wideband, super-wideband, fullband.
    2_500, 5_000, 10_000, 20_000, //
    2_500, 5_000, 10_000, 20_000, //
    2_500, 5_000, 10_000, 20_000, //
    2_500, 5_000, 10_000, 20_000, //
];

/// Packet of this configuration and this code, mono or stereo.
fn first_byte(configuration: usize, stereo: u8, code: u8) -> u8 {
    let configuration = u8::try_from(configuration).unwrap();
    configuration << 3 | stereo << 2 | code
}

/// The 256 possible first bytes: codes 0, 1 and 2 say how many frames
/// there are; code 3 leaves it to the second byte.
#[test]
fn every_first_byte_is_read() {
    let mut seen = std::collections::HashSet::new();
    for (configuration, frame) in FRAME_US.into_iter().enumerate() {
        for stereo in [0, 1] {
            for (code, frames) in [(0, 1), (1, 2), (2, 2)] {
                let byte = first_byte(configuration, stereo, code);
                seen.insert(byte);
                let expected = Some(Duration::from_micros(frame * frames));
                assert_eq!(opus_duration(&[byte]), expected, "{byte:#010b}");
                // What follows changes nothing.
                assert_eq!(opus_duration(&[byte, 0xff, 0]), expected);
            }
            let byte = first_byte(configuration, stereo, 3);
            seen.insert(byte);
            assert_eq!(opus_duration(&[byte]), None, "no count: {byte:#010b}");
        }
    }
    assert_eq!(seen.len(), 256);
}

/// Code 3, for its 256 second bytes: 6 bits of count, the two others say
/// nothing about the duration; never more than 120 ms, never 0 frame.
#[test]
fn the_count_of_the_second_byte_is_bounded() {
    for (configuration, frame) in FRAME_US.into_iter().enumerate() {
        let byte = first_byte(configuration, 1, 3);
        for second in 0..=u8::MAX {
            let total = frame * u64::from(second & 0b0011_1111);
            let valid = (1..=120_000).contains(&total);
            let expected = valid.then(|| Duration::from_micros(total));
            assert_eq!(
                opus_duration(&[byte, second]),
                expected,
                "{byte} {second:#010b}"
            );
        }
    }
}

#[test]
fn an_empty_packet_has_no_duration() {
    assert_eq!(opus_duration(&[]), None);
}
