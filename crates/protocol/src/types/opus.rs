//! Duration of an Opus packet, read from its first bytes (RFC 6716, 3.1 and
//! 3.2): a frame of music is checked without being decoded.

use std::time::Duration;

/// Longest packet allowed by the RFC (R5), in microseconds.
const MAX_PACKET_US: u64 = 120_000;

/// Duration of the sound held by an Opus packet. Its first byte gives the
/// duration of a frame and, but for one code of four, the number of frames;
/// this code reads it in the second byte. `None`: empty packet, missing
/// second byte, no frame, or more than 120 ms.
pub fn opus_duration(packet: &[u8]) -> Option<Duration> {
    let (first, rest) = packet.split_first()?;
    let frames = match first & 0b11 {
        0 => 1,
        1 | 2 => 2,
        _ => u64::from(rest.first()? & 0b11_1111),
    };
    let total = frames * frame_us(first >> 3);
    (1..=MAX_PACKET_US)
        .contains(&total)
        .then(|| Duration::from_micros(total))
}

/// Duration of one frame of this configuration (0 to 31), in microseconds.
fn frame_us(configuration: u8) -> u64 {
    let step = usize::from(configuration & 0b11);
    match configuration {
        // SILK.
        0..=11 => [10_000, 20_000, 40_000, 60_000][step],
        // Hybrid: two durations only.
        12..=15 => [10_000, 20_000][step & 1],
        // CELT.
        _ => [2_500, 5_000, 10_000, 20_000][step],
    }
}
