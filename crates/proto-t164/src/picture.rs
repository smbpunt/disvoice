//! Fake H.264 pictures with a real SPS (so that a server that reads it sees
//! the announced size), and fake sounds: both carry who sent them, which
//! source, which number and when.

use std::time::{SystemTime, UNIX_EPOCH};

/// What a fake picture or sound says about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Sender.
    pub user: u32,
    /// Track of the sender, as chosen by the caller.
    pub track: u8,
    /// Source: changes when the sender swaps its screen or camera.
    pub source: u32,
    /// Number, from 0, one by one on each track.
    pub sequence: u64,
    /// Send time, in microseconds since the Unix epoch.
    pub sent_us: u64,
}

const MAGIC: &[u8; 4] = b"DV12";
const FIELDS_BYTES: usize = 4 + 9 + 3 + 9 + 17 + 17;

/// Now, in microseconds since the Unix epoch.
pub fn now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_micros() as u64)
}

/// ASCII, so that it never looks like a start code.
fn fields(header: Header) -> Vec<u8> {
    let mut text = MAGIC.to_vec();
    text.extend_from_slice(
        format!(
            "{:08x}|{:02x}|{:08x}|{:016x}|{:016x}|",
            header.user, header.track, header.source, header.sequence, header.sent_us
        )
        .as_bytes(),
    );
    text
}

/// Fake sound of `bytes` bytes.
pub fn sound(header: Header, bytes: usize) -> Vec<u8> {
    let mut data = fields(header);
    data.resize(bytes.max(data.len()), 0x5A);
    data
}

/// Fake Annex B picture of `bytes` bytes: SPS, PPS and IDR slice for a key
/// frame, plain slice otherwise.
pub fn picture(header: Header, keyframe: Option<(u32, u32)>, bytes: usize) -> Vec<u8> {
    let mut data = Vec::with_capacity(bytes);
    if let Some((width, height)) = keyframe {
        data.extend_from_slice(&[0, 0, 0, 1]);
        data.extend_from_slice(&sps(width, height));
        data.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xCE, 0x3C, 0x80]);
        data.extend_from_slice(&[0, 0, 0, 1, 0x65]);
    } else {
        data.extend_from_slice(&[0, 0, 0, 1, 0x41]);
    }
    data.extend_from_slice(&fields(header));
    data.resize(bytes.max(data.len()), 0x5A);
    data
}

/// Reads back what [`picture`] or [`sound`] wrote.
pub fn read(data: &[u8]) -> Option<Header> {
    let start = data.windows(4).take(128).position(|bytes| bytes == MAGIC)?;
    let text = std::str::from_utf8(data.get(start + 4..start + FIELDS_BYTES)?).ok()?;
    let mut parts = text.split('|');
    let mut next = || u64::from_str_radix(parts.next()?, 16).ok();
    Some(Header {
        user: next()? as u32,
        track: next()? as u8,
        source: next()? as u32,
        sequence: next()?,
        sent_us: next()?,
    })
}

struct BitWriter {
    bytes: Vec<u8>,
    used: u32,
}

impl BitWriter {
    fn bit(&mut self, bit: bool) {
        if self.used.is_multiple_of(8) {
            self.bytes.push(0);
        }
        if bit && let Some(last) = self.bytes.last_mut() {
            *last |= 0x80 >> (self.used % 8);
        }
        self.used += 1;
    }

    /// Unsigned Exp-Golomb.
    fn ue(&mut self, value: u32) {
        let code = u64::from(value) + 1;
        let length = 64 - code.leading_zeros();
        for _ in 1..length {
            self.bit(false);
        }
        for position in (0..length).rev() {
            self.bit(code >> position & 1 == 1);
        }
    }
}

/// SPS NAL (without start code) of a Constrained Baseline 3.1 stream of
/// this size, cropping included; sizes are even.
pub fn sps(width: u32, height: u32) -> Vec<u8> {
    let (columns, rows) = (width.div_ceil(16), height.div_ceil(16));
    let mut bits = BitWriter {
        bytes: vec![0x67, 0x42, 0xE0, 0x1F],
        used: 32,
    };
    // Set 0, frame numbers on 4 bits, picture order type 2, 1 reference.
    for value in [0, 0, 2, 1] {
        bits.ue(value);
    }
    bits.bit(false);
    bits.ue(columns - 1);
    bits.ue(rows - 1);
    // Frames only, 8x8 inference.
    bits.bit(true);
    bits.bit(true);
    let (right, bottom) = ((columns * 16 - width) / 2, (rows * 16 - height) / 2);
    let cropped = right + bottom > 0;
    bits.bit(cropped);
    if cropped {
        for value in [0, right, 0, bottom] {
            bits.ue(value);
        }
    }
    // No VUI, then the stop bit.
    bits.bit(false);
    bits.bit(true);
    bits.bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::sps_reader as reader;

    #[test]
    fn sps_is_read_back_by_the_real_reader() {
        for size in [
            (1920, 1080),
            (2560, 1440),
            (1280, 720),
            (640, 360),
            (960, 540),
        ] {
            let nal = sps(size.0, size.1);
            assert_eq!(reader::picture_size(&nal), Some(size));
            assert!(
                !nal.windows(3)
                    .any(|bytes| bytes[..2] == [0, 0] && bytes[2] <= 3)
            );
        }
    }

    #[test]
    fn header_round_trips() {
        let header = Header {
            user: 7,
            track: 3,
            source: 9,
            sequence: 1 << 40,
            sent_us: now_us(),
        };
        assert_eq!(
            read(&picture(header, Some((1280, 720)), 9000)),
            Some(header)
        );
        assert_eq!(read(&picture(header, None, 10)), Some(header));
        assert_eq!(read(&sound(header, 160)), Some(header));
        assert_eq!(read(b"nothing"), None);
    }
}
