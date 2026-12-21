//! Chunks of a WebP, checked before its decoder reads them (F412, F414):
//! the WebP decoder allocates a chunk at its announced size before reading
//! it, and reads its metadata without any limit. Every chunk, and every
//! chunk of an animation frame, must lie within the RIFF container, the
//! container within the file and within `MAX_WEBP_BYTES`, and each
//! metadata chunk (EXIF, ICC profile, XMP) within `MAX_METADATA_BYTES`.
//! What follows the container (a tail) is never read by the decoder.

use std::io::{Read, Seek, SeekFrom};

use super::PictureError;
use super::gif_frame::MAX_METADATA_BYTES;

/// Most bytes of the RIFF container of a WebP, 32 MiB: far above an
/// 8-megapixel picture without loss.
pub(super) const MAX_WEBP_BYTES: u64 = 32 * 1024 * 1024;

/// Bytes of a chunk header: its kind and its size.
const HEADER_BYTES: u64 = 8;

/// Bytes of the header of an animation frame, before its own chunks.
const FRAME_HEADER_BYTES: u64 = 16;

/// Checks the chunks of the WebP read from `reader`, then puts it back at
/// its start.
pub(super) fn check_chunks(reader: &mut (impl Read + Seek)) -> Result<(), PictureError> {
    let file = |error: std::io::Error| PictureError::File(error.kind());
    let length = reader.seek(SeekFrom::End(0)).map_err(file)?;
    let (kind, size) = header_at(reader, 0)?;
    if &kind != b"RIFF" {
        return Err(PictureError::Unreadable);
    }
    if size > MAX_WEBP_BYTES {
        return Err(PictureError::TooLarge);
    }
    let end = HEADER_BYTES + size;
    if end > length {
        return Err(PictureError::Unreadable);
    }
    // "WEBP" is checked by the signature, then come the chunks.
    let mut at = HEADER_BYTES + 4;
    while at < end {
        let (kind, size) = header_at(reader, at)?;
        let data = at + HEADER_BYTES;
        let next = data + size + size % 2;
        if next > end {
            return Err(PictureError::Unreadable);
        }
        match &kind {
            b"EXIF" | b"ICCP" | b"XMP " if size > MAX_METADATA_BYTES => {
                return Err(PictureError::TooLarge);
            }
            b"ANMF" => frame_chunks(reader, data, data + size)?,
            _ => {}
        }
        at = next;
    }
    reader.seek(SeekFrom::Start(0)).map_err(file)?;
    Ok(())
}

/// Checks the chunks of the animation frame lying in `start..end`.
fn frame_chunks(reader: &mut (impl Read + Seek), start: u64, end: u64) -> Result<(), PictureError> {
    let mut at = start + FRAME_HEADER_BYTES;
    while at < end {
        let (_, size) = header_at(reader, at)?;
        at += HEADER_BYTES + size + size % 2;
        if at > end {
            return Err(PictureError::Unreadable);
        }
    }
    Ok(())
}

/// Kind and announced size of the chunk at `at`.
fn header_at(reader: &mut (impl Read + Seek), at: u64) -> Result<([u8; 4], u64), PictureError> {
    let mut header = [0; 8];
    reader
        .seek(SeekFrom::Start(at))
        .and_then(|_| reader.read_exact(&mut header))
        .map_err(|_| PictureError::Unreadable)?;
    let [a, b, c, d, s0, s1, s2, s3] = header;
    Ok((
        [a, b, c, d],
        u64::from(u32::from_le_bytes([s0, s1, s2, s3])),
    ))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = kind.to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = chunks.concat();
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(body.len() as u32 + 4).to_le_bytes());
        out.extend_from_slice(b"WEBP");
        out.extend(body);
        out
    }

    fn checked(bytes: &[u8]) -> Result<(), PictureError> {
        let mut reader = Cursor::new(bytes);
        let result = check_chunks(&mut reader);
        if result.is_ok() {
            assert_eq!(reader.position(), 0, "put back at its start");
        }
        result
    }

    #[test]
    fn chunks_within_the_container_pass() {
        let frame = [vec![0; 16], chunk(b"VP8L", b"pixels")].concat();
        let webp = riff(&[chunk(b"VP8X", &[0; 10]), chunk(b"ANMF", &frame)]);
        assert_eq!(checked(&webp), Ok(()));
        let mut tailed = webp.clone();
        tailed.extend_from_slice(b"<script>tail</script>");
        assert_eq!(checked(&tailed), Ok(()));
        let odd = riff(&[chunk(b"VP8L", b"odd")]);
        assert_eq!(checked(&odd), Ok(()));
    }

    /// A chunk announcing more than the container holds is refused before
    /// the decoder allocates it.
    #[test]
    fn a_chunk_beyond_its_container_is_refused() {
        let mut lying = riff(&[chunk(b"VP8L", b"pixels")]);
        lying[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(checked(&lying), Err(PictureError::Unreadable));
        let frame = [vec![0; 16], chunk(b"VP8L", b"pixels")].concat();
        let mut inner = riff(&[chunk(b"ANMF", &frame)]);
        let size_at = 12 + 8 + 16 + 4;
        inner[size_at..size_at + 4].copy_from_slice(&1_000_000_u32.to_le_bytes());
        assert_eq!(checked(&inner), Err(PictureError::Unreadable));
    }

    #[test]
    fn a_container_beyond_the_file_or_its_bound_is_refused() {
        let webp = riff(&[chunk(b"VP8L", b"pixels")]);
        assert_eq!(
            checked(&webp[..webp.len() - 1]),
            Err(PictureError::Unreadable)
        );
        let mut huge = webp.clone();
        huge[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(checked(&huge), Err(PictureError::TooLarge));
        assert_eq!(checked(b"RIFF"), Err(PictureError::Unreadable));
    }

    #[test]
    fn metadata_above_its_bound_is_refused() {
        let big = vec![0; MAX_METADATA_BYTES as usize + 1];
        for kind in [b"EXIF", b"ICCP", b"XMP "] {
            let webp = riff(&[chunk(kind, &big), chunk(b"VP8L", b"pixels")]);
            assert_eq!(checked(&webp), Err(PictureError::TooLarge), "{kind:?}");
            let small = riff(&[chunk(kind, &big[..1024]), chunk(b"VP8L", b"pixels")]);
            assert_eq!(checked(&small), Ok(()), "{kind:?}");
        }
    }
}
