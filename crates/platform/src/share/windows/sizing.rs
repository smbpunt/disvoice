//! Taille des images envoyées (fonction pure, F121) : celle de la source,
//! ramenée dans la taille demandée (1080p par défaut) en gardant ses
//! proportions, jamais agrandie, dimensions paires. Une source plus grande
//! que ce qu'accepte [`FrameSize`] (écran 5K) est réduite elle aussi.

use disvoice_client_core::media::{FrameSize, MediaError};

/// Taille de sortie pour une source de `width` × `height` pixels.
pub(super) fn output_size(
    width: u32,
    height: u32,
    max: FrameSize,
) -> Result<FrameSize, MediaError> {
    let (width, height) = (u64::from(width.max(2)), u64::from(height.max(2)));
    let (max_width, max_height) = (u64::from(max.width()), u64::from(max.height()));
    let (fitted_width, fitted_height) = if width <= max_width && height <= max_height {
        (width, height)
    } else if width * max_height >= height * max_width {
        (max_width, height * max_width / width)
    } else {
        (width * max_height / height, max_height)
    };
    let even = |side: u64| (side as u32 & !1).max(2);
    FrameSize::new(even(fitted_width), even(fitted_height))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: u32, height: u32) -> FrameSize {
        FrameSize::new(width, height).unwrap()
    }

    #[test]
    fn sources_are_fitted_into_1080p_keeping_their_ratio() {
        let hd = FrameSize::FULL_HD;
        assert_eq!(output_size(3840, 2160, hd).unwrap(), hd);
        assert_eq!(output_size(2560, 1440, hd).unwrap(), hd);
        // Ultra-large et portrait.
        assert_eq!(output_size(3440, 1440, hd).unwrap(), size(1920, 802));
        assert_eq!(output_size(1080, 1920, hd).unwrap(), size(606, 1080));
        // Plus petite : gardée, rendue paire.
        assert_eq!(output_size(1280, 720, hd).unwrap(), size(1280, 720));
        assert_eq!(output_size(801, 601, hd).unwrap(), size(800, 600));
        // Au-delà de la taille maximale d'une image (5K) : réduite aussi.
        assert_eq!(output_size(5120, 2880, hd).unwrap(), hd);
        assert_eq!(
            output_size(5120, 2880, FrameSize::QUAD_HD).unwrap(),
            FrameSize::QUAD_HD
        );
        // Minuscule.
        assert_eq!(output_size(1, 1, hd).unwrap(), size(2, 2));
    }
}
