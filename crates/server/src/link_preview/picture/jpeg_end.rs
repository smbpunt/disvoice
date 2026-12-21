//! Layout of a JPEG (F412, F413, F414, choice P4), walked from the start
//! marker to the end marker while streaming, before anything is held in
//! memory:
//!
//! - the sides of its frame header are bounded as soon as they are read
//!   (`sides_within`): a huge JPEG is refused on its header;
//! - a JPEG cut short is refused (the decoder would fill the missing part);
//! - whatever follows the end marker (a script, an archive) is never
//!   handed to the decoder;
//! - the decoder reads its whole input into memory: only the JPEG proper is
//!   read, within `MAX_JPEG_BYTES`;
//! - each scan of a progressive JPEG goes over its whole picture again:
//!   their number is bounded by `MAX_JPEG_SCANS`.

use std::io::{BufRead, Bytes, Read, Seek, SeekFrom, Take};

use super::PictureError;
use super::decode::sides_within;

/// Most bytes of a JPEG, from its start marker to its end marker, 32 MiB:
/// far above an 8-megapixel photograph at the best quality.
pub(super) const MAX_JPEG_BYTES: u64 = 32 * 1024 * 1024;

/// Most scans of a JPEG: a progressive JPEG usually has ten.
pub(super) const MAX_JPEG_SCANS: usize = 100;

/// End of image.
const EOI: u8 = 0xD9;
/// Start of scan: entropy-coded data follows its header.
const SOS: u8 = 0xDA;

/// The bytes of the JPEG read from `reader`, up to and including its end
/// marker, once its layout is checked (`jpeg_length`).
pub(super) fn jpeg_until_end(mut reader: impl BufRead + Seek) -> Result<Vec<u8>, PictureError> {
    let file = |error: std::io::Error| PictureError::File(error.kind());
    let length = jpeg_length(&mut reader)?;
    reader.seek(SeekFrom::Start(0)).map_err(file)?;
    let mut bytes = Vec::with_capacity(usize::try_from(length).unwrap_or(0));
    reader.take(length).read_to_end(&mut bytes).map_err(file)?;
    if bytes.len() as u64 != length {
        return Err(PictureError::Unreadable);
    }
    Ok(bytes)
}

/// Is `marker` that of a frame header (start of frame, any coding)?
fn is_frame(marker: u8) -> bool {
    matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC)
}

/// Length of the JPEG read from `reader`, end marker included; refused
/// when cut short, malformed, of sides out of bounds, longer than
/// `MAX_JPEG_BYTES` or of more than `MAX_JPEG_SCANS` scans.
fn jpeg_length(reader: impl BufRead) -> Result<u64, PictureError> {
    let mut walk = Walk {
        bytes: reader.take(MAX_JPEG_BYTES).bytes(),
        at: 0,
    };
    if (walk.byte()?, walk.byte()?) != (0xFF, 0xD8) {
        return Err(PictureError::Unreadable);
    }
    let mut scans = 0;
    let mut marker = walk.marker()?;
    loop {
        match marker {
            EOI => return Ok(walk.at),
            // Markers without a length: restart, temporary.
            0xD0..=0xD7 | 0x01 => {
                marker = walk.marker()?;
                continue;
            }
            _ => {}
        }
        let length = u16::from_be_bytes([walk.byte()?, walk.byte()?]);
        let mut payload = length.checked_sub(2).ok_or(PictureError::Unreadable)?;
        if is_frame(marker) {
            let [_precision, h0, h1, w0, w1] = walk.array()?;
            let sides = (u16::from_be_bytes([w0, w1]), u16::from_be_bytes([h0, h1]));
            sides_within(u32::from(sides.0), u32::from(sides.1))?;
            payload = payload.checked_sub(5).ok_or(PictureError::Unreadable)?;
        }
        walk.skip(payload)?;
        marker = if marker == SOS {
            scans += 1;
            if scans > MAX_JPEG_SCANS {
                return Err(PictureError::TooLarge);
            }
            walk.after_entropy_data()?
        } else {
            walk.marker()?
        };
    }
}

/// The bytes of a JPEG, read one by one, counted.
struct Walk<R: Read> {
    bytes: Bytes<Take<R>>,
    at: u64,
}

impl<R: Read> Walk<R> {
    fn byte(&mut self) -> Result<u8, PictureError> {
        match self.bytes.next() {
            Some(Ok(byte)) => {
                self.at += 1;
                Ok(byte)
            }
            Some(Err(error)) => Err(PictureError::File(error.kind())),
            // Cut short, or beyond `MAX_JPEG_BYTES`.
            None => Err(PictureError::Unreadable),
        }
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], PictureError> {
        let mut bytes = [0; N];
        for byte in &mut bytes {
            *byte = self.byte()?;
        }
        Ok(bytes)
    }

    fn skip(&mut self, count: u16) -> Result<(), PictureError> {
        for _ in 0..count {
            self.byte()?;
        }
        Ok(())
    }

    /// The next marker: `0xFF`, fill bytes, then its code.
    fn marker(&mut self) -> Result<u8, PictureError> {
        if self.byte()? != 0xFF {
            return Err(PictureError::Unreadable);
        }
        self.code()
    }

    /// The code after a `0xFF`, fill bytes skipped.
    fn code(&mut self) -> Result<u8, PictureError> {
        loop {
            let code = self.byte()?;
            if code != 0xFF {
                return Ok(code);
            }
        }
    }

    /// The marker that ends entropy-coded data: a `0xFF` not followed by a
    /// stuffed zero or a restart marker.
    fn after_entropy_data(&mut self) -> Result<u8, PictureError> {
        loop {
            if self.byte()? != 0xFF {
                continue;
            }
            match self.code()? {
                0x00 | 0xD0..=0xD7 => {}
                marker => return Ok(marker),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// Start, a comment, a scan of four bytes holding a stuffed `FF`, a
    /// restart and fill bytes, the end.
    fn walked() -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xFE, 0, 4, b'h', b'i'];
        jpeg.extend_from_slice(&[0xFF, SOS, 0, 3, 1]);
        jpeg.extend_from_slice(&[0x12, 0xFF, 0x00, 0x34, 0xFF, 0xD0, 0x56]);
        jpeg.extend_from_slice(&[0xFF, 0xFF, 0xFF, EOI]);
        jpeg
    }

    fn length(bytes: &[u8]) -> Result<u64, PictureError> {
        jpeg_length(bytes)
    }

    #[test]
    fn the_jpeg_ends_at_its_end_marker() {
        let jpeg = walked();
        assert_eq!(length(&jpeg), Ok(jpeg.len() as u64));
        let mut polyglot = jpeg.clone();
        polyglot.extend_from_slice(b"<script>alert(1)</script>\xff\xd9PK\x03\x04");
        assert_eq!(jpeg_until_end(Cursor::new(polyglot)), Ok(jpeg));
    }

    /// P4: a JPEG cut anywhere before its end marker is refused.
    #[test]
    fn a_jpeg_cut_short_is_refused() {
        let jpeg = walked();
        for cut in 0..jpeg.len() {
            let result = length(&jpeg[..cut]);
            assert_eq!(result, Err(PictureError::Unreadable), "cut at {cut}");
        }
    }

    #[test]
    fn a_malformed_segment_is_refused() {
        let no_marker = [0xFF, 0xD8, 0x00, 0xFF, EOI];
        assert_eq!(length(&no_marker), Err(PictureError::Unreadable));
        let short_length = [0xFF, 0xD8, 0xFF, 0xFE, 0, 1, 0xFF, EOI];
        assert_eq!(length(&short_length), Err(PictureError::Unreadable));
        let short_frame = [0xFF, 0xD8, 0xFF, 0xC0, 0, 6, 8, 0, 1, 0, 1, 0xFF, EOI];
        assert_eq!(length(&short_frame), Err(PictureError::Unreadable));
        assert_eq!(length(b"\x89PNG"), Err(PictureError::Unreadable));
    }

    /// F412: the sides of the frame header are bounded as soon as they are
    /// read, before anything else of the file.
    #[test]
    fn a_frame_header_out_of_bounds_stops_the_walk() {
        let frame = |width: u16, height: u16| {
            let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xC2, 0, 8, 8];
            jpeg.extend_from_slice(&height.to_be_bytes());
            jpeg.extend_from_slice(&width.to_be_bytes());
            jpeg.push(0);
            // No end: only the header is there.
            jpeg
        };
        let refused = PictureError::Dimensions {
            width: 30_000,
            height: 30_000,
        };
        assert_eq!(length(&frame(30_000, 30_000)), Err(refused));
        assert_eq!(length(&frame(2_828, 2_828)), Err(PictureError::Unreadable));
    }

    #[test]
    fn a_jpeg_of_too_many_scans_is_refused() {
        let scans = |count: usize| {
            let mut jpeg = vec![0xFF, 0xD8];
            for _ in 0..count {
                jpeg.extend_from_slice(&[0xFF, SOS, 0, 3, 1, 0x12]);
            }
            jpeg.extend_from_slice(&[0xFF, EOI]);
            jpeg
        };
        let most = scans(MAX_JPEG_SCANS);
        assert_eq!(length(&most), Ok(most.len() as u64));
        let over = scans(MAX_JPEG_SCANS + 1);
        assert_eq!(length(&over), Err(PictureError::TooLarge));
    }

    /// Only `MAX_JPEG_BYTES` are read: a JPEG whose end lies beyond is
    /// refused.
    #[test]
    fn a_jpeg_longer_than_its_bound_is_refused() {
        let mut long = vec![0xFF, 0xD8];
        let comment = [0xFF, 0xFE, 0xFF, 0xFF];
        let segments = usize::try_from(MAX_JPEG_BYTES).unwrap() / (0xFFFF + 2) + 1;
        for _ in 0..segments {
            long.extend_from_slice(&comment);
            long.resize(long.len() + 0xFFFD, 0);
        }
        long.extend_from_slice(&[0xFF, EOI]);
        assert!(long.len() as u64 > MAX_JPEG_BYTES);
        assert_eq!(length(&long), Err(PictureError::Unreadable));
    }
}
