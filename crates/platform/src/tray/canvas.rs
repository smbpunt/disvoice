//! The pixels of a square picture, as the systems' images take them. Pure,
//! tested on every system: `picture` draws the icon near the clock on it,
//! `badge` the overlay of the taskbar button.

/// A colour: red, green, blue.
pub(crate) type Colour = [u8; 3];

/// A pixel: red, green, blue, alpha (not multiplied into the colour).
pub(crate) type Pixel = [u8; 4];

/// `side` × `side` pixels, row by row from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picture {
    side: usize,
    pixels: Vec<Pixel>,
}

impl Picture {
    /// A transparent picture.
    pub(crate) fn clear(side: usize) -> Self {
        Self {
            side,
            pixels: vec![[0; 4]; side * side],
        }
    }

    /// A shape of one colour with smooth edges: `coverage` says how much of
    /// the pixel centred on (`x`, `y`) the shape covers, from 0 to 1.
    pub(crate) fn shape(
        side: usize,
        [red, green, blue]: Colour,
        coverage: impl Fn(f32, f32) -> f32,
    ) -> Self {
        let mut picture = Self::clear(side);
        for y in 0..side {
            for x in 0..side {
                let covered = coverage(x as f32 + 0.5, y as f32 + 0.5).clamp(0.0, 1.0);
                let alpha = (covered * 255.0).round() as u8;
                if alpha > 0 {
                    picture.set(x, y, [red, green, blue, alpha]);
                }
            }
        }
        picture
    }

    /// Width and height, in pixels.
    pub(crate) fn side(&self) -> usize {
        self.side
    }

    /// Sets the pixel at (`x`, `y`), from the top left; nothing outside.
    pub(crate) fn set(&mut self, x: usize, y: usize, pixel: Pixel) {
        if x < self.side && y < self.side {
            self.pixels[y * self.side + x] = pixel;
        }
    }

    /// The pixel at (`x`, `y`), from the top left.
    #[cfg(test)]
    pub(crate) fn at(&self, x: usize, y: usize) -> Pixel {
        self.pixels[y * self.side + x]
    }

    /// The pixels, row by row from the top.
    #[cfg(test)]
    pub(crate) fn pixels(&self) -> &[Pixel] {
        &self.pixels
    }

    /// The bytes of the pixels, red first (`NSBitmapImageRep`).
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn rgba(&self) -> Vec<u8> {
        self.pixels.iter().flatten().copied().collect()
    }

    /// The bytes of the pixels, blue first (a 32-bit `HICON`).
    #[cfg(any(windows, test))]
    pub(crate) fn bgra(&self) -> Vec<u8> {
        self.pixels
            .iter()
            .flat_map(|&[red, green, blue, alpha]| [blue, green, red, alpha])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_gets_its_order_of_bytes() {
        let mut picture = Picture::clear(2);
        picture.set(1, 0, [1, 2, 3, 4]);
        // Outside: ignored.
        picture.set(2, 0, [9; 4]);
        assert_eq!(picture.rgba()[..8], [0, 0, 0, 0, 1, 2, 3, 4]);
        assert_eq!(picture.bgra()[..8], [0, 0, 0, 0, 3, 2, 1, 4]);
        assert_eq!(picture.rgba().len(), 16);
        assert_eq!(picture.at(0, 1), [0; 4]);
    }
}
