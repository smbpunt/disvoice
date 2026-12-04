//! Plans NV12 des tampons du système, en fonctions pures : un tampon de
//! CoreVideo a un pas (octets par ligne) souvent plus grand que la largeur,
//! et rien ne garantit la marge de sa dernière ligne. Les copies ne lisent
//! et n'écrivent donc jamais au-delà de `(lignes - 1) × pas + largeur`.

use std::time::Duration;

use disvoice_client_core::media::{ColorRange, FrameSize, MediaError, VideoFrame};

/// `420v` : NV12, plage vidéo (16 à 235).
pub(crate) const FORMAT_VIDEO_RANGE: u32 = u32::from_be_bytes(*b"420v");

/// `420f` : NV12, pleine plage (0 à 255), ce que rend ScreenCaptureKit.
pub(crate) const FORMAT_FULL_RANGE: u32 = u32::from_be_bytes(*b"420f");

/// Plage d'un format de pixels NV12 ; `None` pour un autre format.
pub(crate) fn range_of(format: u32) -> Option<ColorRange> {
    match format {
        FORMAT_VIDEO_RANGE => Some(ColorRange::Limited),
        FORMAT_FULL_RANGE => Some(ColorRange::Full),
        _ => None,
    }
}

/// Format de pixels NV12 d'une plage.
pub(crate) fn format_of(range: ColorRange) -> u32 {
    match range {
        ColorRange::Limited => FORMAT_VIDEO_RANGE,
        ColorRange::Full => FORMAT_FULL_RANGE,
    }
}

/// Octets couverts par `rows` lignes de `width` octets au pas `stride`, la
/// dernière sans marge ; `None` si le pas est plus petit que la largeur.
pub(crate) fn plane_len(width: usize, rows: usize, stride: usize) -> Option<usize> {
    if stride < width {
        return None;
    }
    match rows {
        0 => Some(0),
        rows => (rows - 1).checked_mul(stride)?.checked_add(width),
    }
}

/// Plan d'un tampon du système : octets, pas, et lignes visibles.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Plane<'a> {
    /// Au moins [`plane_len`] octets.
    pub(crate) bytes: &'a [u8],
    /// Octets par ligne.
    pub(crate) stride: usize,
}

/// Copie les lignes d'un plan vers `out`, sans leur marge.
fn pack_plane(plane: Plane<'_>, width: usize, rows: usize, out: &mut Vec<u8>) -> Option<()> {
    let needed = plane_len(width, rows, plane.stride)?;
    let bytes = plane.bytes.get(..needed)?;
    for row in 0..rows {
        let start = row * plane.stride;
        out.extend_from_slice(bytes.get(start..start + width)?);
    }
    Some(())
}

/// Image NV12 sans marge à partir de deux plans à pas quelconque.
pub(crate) fn pack(
    size: FrameSize,
    range: ColorRange,
    timestamp: Duration,
    luma: Plane<'_>,
    chroma: Plane<'_>,
) -> Result<VideoFrame, MediaError> {
    let (width, height) = (size.width() as usize, size.height() as usize);
    let mut data = Vec::with_capacity(size.nv12_len());
    pack_plane(luma, width, height, &mut data)
        .and_then(|()| pack_plane(chroma, width, height / 2, &mut data))
        .ok_or(MediaError::InvalidFrame("plans NV12 trop courts"))?;
    VideoFrame::new(size, range, timestamp, data)
}

/// Copie les lignes de `rows × width` octets de `source` (sans marge) dans
/// `target`, au pas `stride`. La marge de `target` n'est pas écrite.
pub(crate) fn unpack_plane(
    source: &[u8],
    width: usize,
    rows: usize,
    target: &mut [u8],
    stride: usize,
) -> Result<(), MediaError> {
    let fits = width.checked_mul(rows) == Some(source.len())
        && plane_len(width, rows, stride).is_some_and(|len| target.len() >= len);
    if !fits {
        return Err(MediaError::InvalidFrame("plan de destination trop court"));
    }
    if width == 0 {
        return Ok(());
    }
    for (row, line) in source.chunks_exact(width).enumerate() {
        let start = row * stride;
        target[start..start + width].copy_from_slice(line);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_formats_map_to_ranges() {
        assert_eq!(range_of(0x3432_3076), Some(ColorRange::Limited));
        assert_eq!(range_of(0x3432_3066), Some(ColorRange::Full));
        assert_eq!(range_of(u32::from_be_bytes(*b"BGRA")), None);
        for range in [ColorRange::Limited, ColorRange::Full] {
            assert_eq!(range_of(format_of(range)), Some(range));
        }
    }

    #[test]
    fn the_last_row_needs_no_padding() {
        assert_eq!(plane_len(4, 2, 6), Some(10));
        assert_eq!(plane_len(4, 0, 6), Some(0));
        assert_eq!(plane_len(4, 2, 3), None);
        assert_eq!(plane_len(usize::MAX, 3, usize::MAX), None);
    }

    #[test]
    fn strided_planes_are_packed_even_without_trailing_padding() {
        let size = FrameSize::new(4, 2).unwrap();
        // Pas de 6 octets ; la dernière ligne s'arrête à la largeur.
        let luma = [1, 2, 3, 4, 0, 0, 5, 6, 7, 8];
        let chroma = [9, 10, 11, 12];
        let frame = pack(
            size,
            ColorRange::Full,
            Duration::from_millis(5),
            Plane {
                bytes: &luma,
                stride: 6,
            },
            Plane {
                bytes: &chroma,
                stride: 8,
            },
        )
        .unwrap();
        assert_eq!(frame.luma(), &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(frame.chroma(), &[9, 10, 11, 12]);
        assert_eq!(frame.timestamp(), Duration::from_millis(5));
        let short = Plane {
            bytes: &luma[..9],
            stride: 6,
        };
        let chroma = Plane {
            bytes: &chroma,
            stride: 4,
        };
        assert!(pack(size, ColorRange::Full, Duration::ZERO, short, chroma).is_err());
    }

    #[test]
    fn packed_rows_are_written_at_the_target_stride() {
        let mut target = [0xffu8; 10];
        unpack_plane(&[1, 2, 3, 4, 5, 6, 7, 8], 4, 2, &mut target, 6).unwrap();
        assert_eq!(target, [1, 2, 3, 4, 0xff, 0xff, 5, 6, 7, 8]);
        assert!(unpack_plane(&[1, 2, 3, 4, 5, 6, 7, 8], 4, 2, &mut target[..9], 6).is_err());
        assert!(unpack_plane(&[1, 2, 3], 4, 2, &mut target, 6).is_err());
        assert!(unpack_plane(&[1, 2, 3, 4, 5, 6, 7, 8], 4, 2, &mut target, 3).is_err());
    }
}
