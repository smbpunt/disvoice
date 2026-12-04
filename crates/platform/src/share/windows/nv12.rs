//! Lecture d'images NV12 dans une mémoire à pas de ligne (fonctions
//! pures) : texture GPU relue, ou tampon rendu par le décodeur.
//!
//! La dernière ligne d'un plan peut ne faire que `largeur` octets (rien ne
//! garantit le remplissage jusqu'au pas) : les longueurs exigées en
//! tiennent compte ([`plane_len`]).

use std::time::Duration;

use disvoice_client_core::media::{ColorRange, FrameSize, MediaError, VideoFrame};

/// Octets nécessaires à `rows` lignes de `width` octets espacées de
/// `pitch` : la dernière ligne s'arrête à `width`.
pub(super) fn plane_len(pitch: usize, width: usize, rows: usize) -> Option<usize> {
    match rows {
        0 => Some(0),
        _ => pitch.checked_mul(rows - 1)?.checked_add(width),
    }
}

fn too_short() -> MediaError {
    MediaError::InvalidFrame("plans NV12 trop courts")
}

/// Copie les `rows` premières lignes d'un plan dans `out`.
fn copy_plane(
    out: &mut Vec<u8>,
    plane: &[u8],
    pitch: usize,
    width: usize,
    rows: usize,
) -> Result<(), MediaError> {
    if pitch < width {
        return Err(MediaError::InvalidFrame(
            "pas de ligne plus court que l'image",
        ));
    }
    let needed = plane_len(pitch, width, rows).ok_or_else(too_short)?;
    let plane = plane.get(..needed).ok_or_else(too_short)?;
    for row in 0..rows {
        out.extend_from_slice(&plane[row * pitch..row * pitch + width]);
    }
    Ok(())
}

/// Image NV12 de `size` (plage limitée) depuis un plan de luminance et un
/// plan de chrominance, chacun avec son pas.
pub(super) fn frame_from_planes(
    size: FrameSize,
    timestamp: Duration,
    (luma, luma_pitch): (&[u8], usize),
    (chroma, chroma_pitch): (&[u8], usize),
) -> Result<VideoFrame, MediaError> {
    let (width, height) = (size.width() as usize, size.height() as usize);
    let mut data = Vec::with_capacity(size.nv12_len());
    copy_plane(&mut data, luma, luma_pitch, width, height)?;
    copy_plane(&mut data, chroma, chroma_pitch, width, height / 2)?;
    VideoFrame::new(size, ColorRange::Limited, timestamp, data)
}

/// Image NV12 d'un tampon contigu : luminance sur `plane_height` lignes de
/// `pitch` octets (hauteur alignée par le décodeur, 1088 pour 1080), puis
/// chrominance au même pas ; recadrée à `size`.
pub(super) fn frame_from_buffer(
    bytes: &[u8],
    pitch: usize,
    plane_height: usize,
    size: FrameSize,
) -> Result<VideoFrame, MediaError> {
    let plane_height = plane_height.max(size.height() as usize);
    let chroma_start = pitch.checked_mul(plane_height).ok_or_else(too_short)?;
    let chroma = bytes.get(chroma_start..).ok_or_else(too_short)?;
    frame_from_planes(size, Duration::ZERO, (bytes, pitch), (chroma, pitch))
}

/// Pas des lignes d'un tampon décodé contigu : `MF_MT_DEFAULT_STRIDE` s'il
/// est annoncé et positif, sinon la largeur du tampon (partie haute de
/// `MF_MT_FRAME_SIZE`, alignée par le décodeur), jamais moins que la
/// largeur affichée. Prendre la largeur affichée cisaillerait l'image dès
/// qu'elle n'est pas un multiple de 16.
pub(super) fn contiguous_pitch(
    default_stride: Option<u32>,
    buffer_width: u32,
    width: u32,
) -> usize {
    let announced = default_stride
        .map(|stride| stride as i32)
        .filter(|stride| *stride > 0)
        .map_or(buffer_width, |stride| stride as u32);
    announced.max(width) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_contiguous_pitch_is_the_buffer_width_without_a_stride() {
        assert_eq!(contiguous_pitch(None, 1376, 1366), 1376);
        assert_eq!(contiguous_pitch(Some(1408), 1376, 1366), 1408);
        // Pas négatif (image à l'envers) ou nul : ignoré.
        assert_eq!(contiguous_pitch(Some((-1376i32) as u32), 1376, 1366), 1376);
        assert_eq!(contiguous_pitch(Some(0), 1376, 1366), 1376);
        assert_eq!(contiguous_pitch(None, 0, 606), 606);
    }

    /// Tampon de `pitch` × (`plane_height` + `plane_height / 2`) octets :
    /// luminance `10 + ligne`, chrominance `200 + ligne`, remplissage 0.
    fn buffer(width: usize, pitch: usize, plane_height: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; pitch * (plane_height + plane_height / 2)];
        for row in 0..plane_height {
            bytes[row * pitch..row * pitch + width].fill(10 + row as u8);
        }
        for row in 0..plane_height / 2 {
            let start = (plane_height + row) * pitch;
            bytes[start..start + width].fill(200 + row as u8);
        }
        bytes
    }

    #[test]
    fn the_chroma_plane_starts_after_the_aligned_height() {
        let size = FrameSize::new(6, 4).unwrap();
        // Pas de 8, hauteur alignée à 8 (comme 1088 pour 1080).
        let frame = frame_from_buffer(&buffer(6, 8, 8), 8, 8, size).unwrap();
        assert_eq!(
            frame.luma(),
            [10; 6]
                .iter()
                .chain(&[11; 6])
                .chain(&[12; 6])
                .chain(&[13; 6])
                .copied()
                .collect::<Vec<_>>()
        );
        assert_eq!(&frame.data()[24..], [[200u8; 6], [201; 6]].concat());
    }

    #[test]
    fn the_last_row_may_stop_at_the_width() {
        let size = FrameSize::new(6, 4).unwrap();
        let luma = buffer(6, 8, 4);
        let chroma_start = 8 * 4;
        // Dernière ligne de chaque plan coupée à la largeur.
        let luma_plane = &luma[..plane_len(8, 6, 4).unwrap()];
        let chroma_plane = &luma[chroma_start..chroma_start + plane_len(8, 6, 2).unwrap()];
        assert_eq!(luma_plane.len(), 30);
        let frame =
            frame_from_planes(size, Duration::ZERO, (luma_plane, 8), (chroma_plane, 8)).unwrap();
        assert_eq!(frame.data().len(), size.nv12_len());
        // Un octet de moins : refusé.
        let short = &chroma_plane[..chroma_plane.len() - 1];
        assert!(frame_from_planes(size, Duration::ZERO, (luma_plane, 8), (short, 8)).is_err());
    }

    #[test]
    fn bad_pitches_and_short_buffers_are_errors() {
        let size = FrameSize::new(6, 4).unwrap();
        assert!(
            frame_from_buffer(&buffer(6, 8, 8), 4, 8, size).is_err(),
            "pas < largeur"
        );
        assert!(frame_from_buffer(&[0; 10], 8, 8, size).is_err());
        assert!(frame_from_buffer(&[], usize::MAX, 8, size).is_err());
        assert_eq!(plane_len(usize::MAX, 1, 3), None);
        assert_eq!(plane_len(8, 6, 0), Some(0));
    }
}
