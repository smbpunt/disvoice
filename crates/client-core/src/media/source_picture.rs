//! Still pictures of the listed sources (F451, F452): thumbnail of a
//! screen or a window, or the icon of its application when the window
//! cannot be drawn. Plain pixels, validated, ready for the interface.

use super::MediaError;

/// Thumbnails fit within this width and height, in pixels.
pub const THUMBNAIL_BOX: (u32, u32) = (480, 270);

/// Small still image: blue, green, red, alpha (not premultiplied), row by
/// row from the top. Never empty.
#[derive(Clone, PartialEq, Eq)]
pub struct SourceImage {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

impl SourceImage {
    /// Validates an image: four bytes per pixel, at least one pixel.
    pub fn new(width: u32, height: u32, bgra: Vec<u8>) -> Result<Self, MediaError> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if bgra.is_empty() || expected != Some(bgra.len()) {
            return Err(MediaError::InvalidFrame(
                "thumbnail size does not match its pixels",
            ));
        }
        Ok(Self {
            width,
            height,
            bgra,
        })
    }

    /// Width, in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height, in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The pixels, row by row from the top.
    pub fn bgra(&self) -> &[u8] {
        &self.bgra
    }

    /// Gives the pixels away without copying them.
    pub fn into_bgra(self) -> Vec<u8> {
        self.bgra
    }
}

/// Size only: the pixels show someone's screen, and never go to a log.
impl std::fmt::Debug for SourceImage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "SourceImage({}x{})", self.width, self.height)
    }
}

/// What can be shown of a listed source now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourcePicture {
    /// The source as it is, reduced within [`THUMBNAIL_BOX`].
    Thumbnail(SourceImage),
    /// The source could not be drawn (frozen window, refusal): the icon of
    /// its application.
    Icon(SourceImage),
    /// Nothing to show but the name.
    Missing,
}

impl SourcePicture {
    /// What to show after a refresh, `self` being the new picture: a
    /// source that can no longer be drawn keeps its previous thumbnail,
    /// then its icon (F452). The previous picture stays with the caller,
    /// so that nothing outlives the launcher (F451).
    #[must_use]
    pub fn or_previous(self, previous: Self) -> Self {
        match (self, previous) {
            (new @ Self::Thumbnail(_), _) => new,
            (Self::Icon(_) | Self::Missing, kept @ Self::Thumbnail(_)) => kept,
            (new @ Self::Icon(_), Self::Icon(_) | Self::Missing) => new,
            (Self::Missing, kept @ (Self::Icon(_) | Self::Missing)) => kept,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(shade: u8) -> SourceImage {
        SourceImage::new(1, 1, vec![shade; 4]).unwrap()
    }

    #[test]
    fn an_image_has_four_bytes_per_pixel_and_is_never_empty() {
        let image = SourceImage::new(2, 3, vec![7; 24]).unwrap();
        assert_eq!((image.width(), image.height()), (2, 3));
        assert_eq!(image.bgra().len(), 24);
        assert_eq!(format!("{image:?}"), "SourceImage(2x3)");
        assert_eq!(image.into_bgra(), vec![7; 24]);
        for (width, height, length) in [(2, 3, 23), (2, 3, 28), (0, 3, 0), (u32::MAX, u32::MAX, 4)]
        {
            assert!(SourceImage::new(width, height, vec![0; length]).is_err());
        }
    }

    #[test]
    fn a_frozen_window_keeps_its_thumbnail_then_its_icon() {
        use SourcePicture::{Icon, Missing, Thumbnail};
        let (old, new) = (image(1), image(2));
        let cases = [
            (
                Thumbnail(new.clone()),
                Thumbnail(old.clone()),
                Thumbnail(new.clone()),
            ),
            (Thumbnail(new.clone()), Missing, Thumbnail(new.clone())),
            (
                Icon(new.clone()),
                Thumbnail(old.clone()),
                Thumbnail(old.clone()),
            ),
            (Missing, Thumbnail(old.clone()), Thumbnail(old.clone())),
            (Icon(new.clone()), Missing, Icon(new.clone())),
            (Icon(new.clone()), Icon(old.clone()), Icon(new)),
            (Missing, Icon(old.clone()), Icon(old)),
            (Missing, Missing, Missing),
        ];
        for (new, previous, expected) in cases {
            assert_eq!(new.or_previous(previous), expected);
        }
    }
}
