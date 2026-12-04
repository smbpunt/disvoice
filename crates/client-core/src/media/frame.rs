//! Images qui traversent les traits de la chaîne de partage : images NV12
//! en mémoire (capture → encodeur, décodeur → affichage) et images H.264
//! encodées (encodeur → réseau → décodeur).
//!
//! NV12 : un plan de luminance (Y) de `largeur × hauteur` octets, suivi d'un
//! plan de chrominance entrelacée (U, V) de `largeur × hauteur / 2` octets,
//! sans marge en fin de ligne. Une implémentation dont les lignes ont un
//! pas plus grand (tampon du système) passe par [`VideoFrame::from_planes`].

use std::time::Duration;

use super::MediaError;

/// Plus grande dimension acceptée, en pixels (au-delà de la 4K).
pub const MAX_DIMENSION: u32 = 4096;

/// Taille d'une image : dimensions paires (NV12 sous-échantillonne la
/// chrominance par deux), de 2 à [`MAX_DIMENSION`] pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrameSize {
    width: u32,
    height: u32,
}

impl FrameSize {
    /// 1080p.
    pub const FULL_HD: Self = Self {
        width: 1920,
        height: 1080,
    };

    /// 1440p, le plafond du réglage « Source » (F121).
    pub const QUAD_HD: Self = Self {
        width: 2560,
        height: 1440,
    };

    /// Valide une taille : dimensions paires, de 2 à [`MAX_DIMENSION`].
    pub fn new(width: u32, height: u32) -> Result<Self, MediaError> {
        let valid = |side: u32| (2..=MAX_DIMENSION).contains(&side) && side.is_multiple_of(2);
        if valid(width) && valid(height) {
            Ok(Self { width, height })
        } else {
            Err(MediaError::InvalidFrame(
                "dimensions impaires ou hors bornes",
            ))
        }
    }

    /// Largeur, en pixels.
    pub fn width(self) -> u32 {
        self.width
    }

    /// Hauteur, en pixels.
    pub fn height(self) -> u32 {
        self.height
    }

    /// Nombre de pixels.
    pub fn pixels(self) -> usize {
        self.width as usize * self.height as usize
    }

    /// Octets d'une image NV12 de cette taille.
    pub fn nv12_len(self) -> usize {
        self.pixels() * 3 / 2
    }

    /// Plus grande taille qui tient dans `bounds` en gardant les
    /// proportions, sans jamais agrandir (dimensions arrondies au pair
    /// inférieur). Une source déjà plus petite garde sa taille (F121).
    pub fn fit_within(self, bounds: Self) -> Self {
        if self.width <= bounds.width && self.height <= bounds.height {
            return self;
        }
        // Le côté le plus contraint décide ; calcul en entiers, sans arrondi
        // vers le haut.
        let (width, height) = if u64::from(self.width) * u64::from(bounds.height)
            >= u64::from(self.height) * u64::from(bounds.width)
        {
            let height = u64::from(self.height) * u64::from(bounds.width) / u64::from(self.width);
            (bounds.width, height as u32)
        } else {
            let width = u64::from(self.width) * u64::from(bounds.height) / u64::from(self.height);
            (width as u32, bounds.height)
        };
        let even = |side: u32| (side & !1).max(2);
        Self {
            width: even(width),
            height: even(height),
        }
    }
}

/// Plage des valeurs de luminance et de chrominance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorRange {
    /// 16 à 235 (luminance) : la norme vidéo, celle de Media Foundation.
    #[default]
    Limited,
    /// 0 à 255 : ce que rend ScreenCaptureKit (`420f`).
    Full,
}

/// Image NV12 en mémoire, avec son instant de capture.
#[derive(Clone, PartialEq, Eq)]
pub struct VideoFrame {
    size: FrameSize,
    range: ColorRange,
    timestamp: Duration,
    data: Vec<u8>,
}

impl VideoFrame {
    /// Image NV12 sans marge : `data` fait exactement
    /// [`FrameSize::nv12_len`] octets. `timestamp` est l'instant de capture,
    /// compté depuis le début du partage (horloge monotone de la source).
    pub fn new(
        size: FrameSize,
        range: ColorRange,
        timestamp: Duration,
        data: Vec<u8>,
    ) -> Result<Self, MediaError> {
        if data.len() != size.nv12_len() {
            return Err(MediaError::InvalidFrame("taille des plans NV12"));
        }
        Ok(Self {
            size,
            range,
            timestamp,
            data,
        })
    }

    /// Copie une image NV12 dont les lignes ont un pas (`luma_stride`,
    /// `chroma_stride`, en octets) au moins égal à la largeur, comme les
    /// tampons des systèmes.
    pub fn from_planes(
        size: FrameSize,
        range: ColorRange,
        timestamp: Duration,
        (luma, luma_stride): (&[u8], usize),
        (chroma, chroma_stride): (&[u8], usize),
    ) -> Result<Self, MediaError> {
        let width = size.width() as usize;
        let height = size.height() as usize;
        let fits = |plane: &[u8], stride: usize, rows: usize| {
            stride >= width
                && rows
                    .checked_mul(stride)
                    .is_some_and(|len| plane.len() >= len)
        };
        if !fits(luma, luma_stride, height) || !fits(chroma, chroma_stride, height / 2) {
            return Err(MediaError::InvalidFrame("plans NV12 trop courts"));
        }
        let mut data = Vec::with_capacity(size.nv12_len());
        for row in luma.chunks(luma_stride).take(height) {
            data.extend_from_slice(&row[..width]);
        }
        for row in chroma.chunks(chroma_stride).take(height / 2) {
            data.extend_from_slice(&row[..width]);
        }
        Self::new(size, range, timestamp, data)
    }

    /// Taille de l'image.
    pub fn size(&self) -> FrameSize {
        self.size
    }

    /// Plage des valeurs.
    pub fn range(&self) -> ColorRange {
        self.range
    }

    /// Instant de capture, depuis le début du partage.
    pub fn timestamp(&self) -> Duration {
        self.timestamp
    }

    /// Plan de luminance (Y), `largeur × hauteur` octets.
    pub fn luma(&self) -> &[u8] {
        &self.data[..self.size.pixels()]
    }

    /// Plan de chrominance entrelacée (U, V), `largeur × hauteur / 2`
    /// octets.
    pub fn chroma(&self) -> &[u8] {
        &self.data[self.size.pixels()..]
    }

    /// Les deux plans à la suite.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// La même image, à un autre instant.
    pub(crate) fn with_timestamp(self, timestamp: Duration) -> Self {
        Self { timestamp, ..self }
    }
}

impl std::fmt::Debug for VideoFrame {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VideoFrame")
            .field("size", &self.size)
            .field("range", &self.range)
            .field("timestamp", &self.timestamp)
            .finish_non_exhaustive()
    }
}

/// Nature d'une image H.264 : image clé (IDR, précédée de SPS et PPS) ou
/// image ordinaire, qui dépend des précédentes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    /// Image clé : décodable seule.
    Key,
    /// Image ordinaire.
    Delta,
}

/// Image H.264 encodée, telle qu'elle part sur le réseau : NAL au format
/// Annex B (codes de début `00 00 00 01` ou `00 00 01`), sans image B. Une
/// image clé (IDR) est précédée de ses jeux de paramètres (SPS, PPS), pour
/// qu'un spectateur qui arrive puisse décoder à partir d'elle.
#[derive(Clone, PartialEq, Eq)]
pub struct EncodedFrame {
    data: Vec<u8>,
    kind: FrameKind,
    timestamp: Duration,
}

impl EncodedFrame {
    /// Image encodée de nature `kind`. Une image vide est refusée.
    pub fn new(data: Vec<u8>, kind: FrameKind, timestamp: Duration) -> Result<Self, MediaError> {
        if data.is_empty() {
            return Err(MediaError::InvalidFrame("image encodée vide"));
        }
        Ok(Self {
            data,
            kind,
            timestamp,
        })
    }

    /// Octets Annex B.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Image clé (IDR, avec SPS et PPS).
    pub fn is_keyframe(&self) -> bool {
        self.kind == FrameKind::Key
    }

    /// Instant de capture de l'image source.
    pub fn timestamp(&self) -> Duration {
        self.timestamp
    }

    pub(crate) fn into_data(self) -> Vec<u8> {
        self.data
    }
}

impl std::fmt::Debug for EncodedFrame {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EncodedFrame")
            .field("bytes", &self.data.len())
            .field("kind", &self.kind)
            .field("timestamp", &self.timestamp)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: u32, height: u32) -> FrameSize {
        FrameSize::new(width, height).unwrap()
    }

    #[test]
    fn sizes_are_even_and_bounded() {
        assert!(FrameSize::new(1920, 1080).is_ok());
        assert!(FrameSize::new(1921, 1080).is_err());
        assert!(FrameSize::new(0, 1080).is_err());
        assert!(FrameSize::new(4098, 1080).is_err());
        assert_eq!(size(1920, 1080).nv12_len(), 1920 * 1080 * 3 / 2);
    }

    #[test]
    fn a_source_is_fitted_without_upscaling() {
        // 4K 16:9 → 1080p ; 21:9 → largeur pleine ; portrait → hauteur pleine.
        assert_eq!(
            size(3840, 2160).fit_within(FrameSize::FULL_HD),
            FrameSize::FULL_HD
        );
        assert_eq!(
            size(3440, 1440).fit_within(FrameSize::FULL_HD),
            size(1920, 802)
        );
        assert_eq!(
            size(1080, 1920).fit_within(FrameSize::FULL_HD),
            size(606, 1080)
        );
        // Une fenêtre plus petite garde sa taille (F121).
        assert_eq!(
            size(1280, 720).fit_within(FrameSize::FULL_HD),
            size(1280, 720)
        );
        assert_eq!(
            size(2560, 1600).fit_within(FrameSize::QUAD_HD),
            size(2304, 1440)
        );
    }

    #[test]
    fn planes_with_a_stride_are_copied_row_by_row() {
        let size = size(4, 2);
        let luma = [1, 2, 3, 4, 0, 0, 5, 6, 7, 8, 0, 0];
        let chroma = [9, 10, 11, 12, 0, 0];
        let frame = VideoFrame::from_planes(
            size,
            ColorRange::Full,
            Duration::ZERO,
            (&luma, 6),
            (&chroma, 6),
        )
        .unwrap();
        assert_eq!(frame.luma(), &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(frame.chroma(), &[9, 10, 11, 12]);
        let short = VideoFrame::from_planes(
            size,
            ColorRange::Full,
            Duration::ZERO,
            (&luma[..10], 6),
            (&chroma, 6),
        );
        assert!(short.is_err());
        assert!(VideoFrame::new(size, ColorRange::Full, Duration::ZERO, vec![0; 11]).is_err());
        assert!(EncodedFrame::new(Vec::new(), FrameKind::Key, Duration::ZERO).is_err());
    }
}
