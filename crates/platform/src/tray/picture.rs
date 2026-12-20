//! Pictures drawn for Windows, which has no system symbol for the icon
//! and no text for the taskbar badge (T116): the image of each voice
//! state with its dot (F351, F354), and the badge's number, "99+" or dot
//! on a red disc. Pure pixels, tested on every system; `windows.rs` turns
//! them into `HICON`s.

use disvoice_client_core::desktop::{Badge, TrayLook, TrayVoice};

/// Side of a picture, in pixels: the system scales it to the icon's size.
pub(crate) const SIDE: usize = 32;

/// A pixel, blue, green, red, alpha (the order of a 32-bit `HICON`).
pub(crate) type Pixel = [u8; 4];

const CLEAR: Pixel = [0, 0, 0, 0];
const WHITE: Pixel = [255, 255, 255, 255];
const GREY: Pixel = [140, 140, 140, 255];
const GREEN: Pixel = [80, 175, 35, 255];
const BRIGHT_GREEN: Pixel = [110, 230, 60, 255];
const ORANGE: Pixel = [0, 140, 240, 255];
const RED: Pixel = [50, 50, 220, 255];

/// `SIDE` × `SIDE` pixels, row by row from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picture {
    pixels: Vec<Pixel>,
}

impl Picture {
    fn new() -> Self {
        Self {
            pixels: vec![CLEAR; SIDE * SIDE],
        }
    }

    /// The pixel at (`x`, `y`), from the top left.
    #[cfg(test)]
    fn at(&self, x: usize, y: usize) -> Pixel {
        self.pixels[y * SIDE + x]
    }

    /// The pixels, row by row from the top, as bytes.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        self.pixels.iter().flatten().copied().collect()
    }

    fn set(&mut self, x: usize, y: usize, pixel: Pixel) {
        if x < SIDE && y < SIDE {
            self.pixels[y * SIDE + x] = pixel;
        }
    }

    /// Disc of `radius` around (`cx`, `cy`); a ring when `inner` is set.
    fn disc(&mut self, (cx, cy): (f32, f32), radius: f32, inner: Option<f32>, pixel: Pixel) {
        for y in 0..SIDE {
            for x in 0..SIDE {
                let distance = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                if distance <= radius && inner.is_none_or(|inner| distance > inner) {
                    self.set(x, y, pixel);
                }
            }
        }
    }

    /// Three white bars of a sound wave in the middle, the centre one
    /// taller: drawn over a disc, they make "speaking" stand out of "in
    /// voice" at 16 pixels.
    fn wave(&mut self) {
        let middle = SIDE / 2;
        for (left, half) in [(middle - 8, 5), (middle - 2, 8), (middle + 4, 5)] {
            for y in middle - half..middle + half {
                for x in left..left + 4 {
                    self.set(x, y, WHITE);
                }
            }
        }
    }

    /// Bar from the bottom left to the top right, across the disc.
    fn slash(&mut self, pixel: Pixel) {
        for step in 7..SIDE - 7 {
            for width in 0..3 {
                self.set(step + width, SIDE - 1 - step, pixel);
            }
        }
    }
}

/// The icon of the notification area: a disc per voice state (grey ring
/// out of voice, green disc in voice, a brighter green disc with a white
/// sound wave while I speak, orange then red crossed disc for the
/// microphone then the sound muted), a red dot at the top right for the
/// unreads.
pub(crate) fn tray(look: TrayLook) -> Picture {
    let mut picture = Picture::new();
    let centre = (SIDE as f32 / 2.0, SIDE as f32 / 2.0);
    let radius = SIDE as f32 / 2.0 - 2.0;
    match look.voice {
        TrayVoice::OutOfVoice => picture.disc(centre, radius, Some(radius - 4.0), GREY),
        TrayVoice::InVoice => picture.disc(centre, radius, None, GREEN),
        TrayVoice::Speaking => {
            picture.disc(centre, radius, None, BRIGHT_GREEN);
            picture.wave();
        }
        TrayVoice::MicMuted => {
            picture.disc(centre, radius, None, ORANGE);
            picture.slash(WHITE);
        }
        TrayVoice::SoundMuted => {
            picture.disc(centre, radius, None, RED);
            picture.slash(WHITE);
        }
    }
    if look.dot {
        let corner = (SIDE as f32 - 7.0, 7.0);
        picture.disc(corner, 7.0, None, WHITE);
        picture.disc(corner, 5.0, None, RED);
    }
    picture
}

/// Digits and "+" in 3 × 5 cells, one bit per pixel, top row first.
fn glyph(character: char) -> Option<[u8; 5]> {
    Some(match character {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        '+' => [0b000, 0b010, 0b111, 0b010, 0b000],
        _ => return None,
    })
}

/// Scale of the glyphs: 6 × 10 pixels each.
const SCALE: usize = 2;

/// The taskbar badge: a red disc with the number or "99+" in white, a red
/// dot alone, or nothing.
pub(crate) fn badge(badge: Badge) -> Option<Picture> {
    let label = badge.label()?;
    let mut picture = Picture::new();
    let centre = (SIDE as f32 / 2.0, SIDE as f32 / 2.0);
    match badge {
        Badge::Nothing => return None,
        Badge::Dot => picture.disc(centre, SIDE as f32 / 4.0, None, RED),
        Badge::Count(_) => {
            picture.disc(centre, SIDE as f32 / 2.0, None, RED);
            write(&mut picture, &label);
        }
    }
    Some(picture)
}

/// `text` centred, in white.
fn write(picture: &mut Picture, text: &str) {
    let glyphs: Vec<[u8; 5]> = text.chars().filter_map(glyph).collect();
    let advance = 4 * SCALE;
    let width = (glyphs.len() * advance).saturating_sub(SCALE);
    let left = SIDE.saturating_sub(width) / 2;
    let top = (SIDE - 5 * SCALE) / 2;
    for (index, rows) in glyphs.iter().enumerate() {
        for (row, bits) in rows.iter().enumerate() {
            for column in 0..3 {
                if bits & (0b100 >> column) == 0 {
                    continue;
                }
                for dy in 0..SCALE {
                    for dx in 0..SCALE {
                        let x = left + index * advance + column * SCALE + dx;
                        picture.set(x, top + row * SCALE + dy, WHITE);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIDDLE: usize = SIDE / 2;

    fn look(voice: TrayVoice, dot: bool) -> TrayLook {
        TrayLook { voice, dot }
    }

    fn white_pixels(picture: &Picture) -> usize {
        picture
            .pixels
            .iter()
            .filter(|&&pixel| pixel == WHITE)
            .count()
    }

    /// F351: each voice state has its own picture; the dot only adds to
    /// it.
    #[test]
    fn each_voice_state_is_drawn_apart() {
        let voices = [
            TrayVoice::OutOfVoice,
            TrayVoice::InVoice,
            TrayVoice::MicMuted,
            TrayVoice::SoundMuted,
            TrayVoice::Speaking,
        ];
        let pictures = voices.map(|voice| tray(look(voice, false)));
        for (index, picture) in pictures.iter().enumerate() {
            assert!(!pictures[index + 1..].contains(picture), "{index}");
        }
        assert_eq!(pictures[0].at(MIDDLE, MIDDLE), CLEAR, "a ring out of voice");
        assert_eq!(pictures[0].at(MIDDLE, 3), GREY);
        assert_eq!(pictures[1].at(MIDDLE, MIDDLE), GREEN);
        assert_eq!(pictures[2].at(4, MIDDLE), ORANGE);
        assert_eq!(pictures[3].at(4, MIDDLE), RED);
        assert!(white_pixels(&pictures[2]) > 0, "crossed out");
        assert_eq!(pictures[4].at(4, MIDDLE), BRIGHT_GREEN);
        assert_eq!(pictures[4].at(MIDDLE, MIDDLE), WHITE, "the wave");
        assert_eq!(white_pixels(&pictures[1]), 0, "no wave in voice");
        assert_eq!(pictures[0].bytes().len(), SIDE * SIDE * 4);
    }

    /// F354: the dot sits at the top right, on every state.
    #[test]
    fn the_dot_is_drawn_at_the_top_right() {
        for voice in [
            TrayVoice::OutOfVoice,
            TrayVoice::Speaking,
            TrayVoice::SoundMuted,
        ] {
            let dotted = tray(look(voice, true));
            assert_eq!(dotted.at(SIDE - 7, 7), RED);
            // Its white rim stands out of the disc.
            assert_eq!(dotted.at(SIDE - 7, 1), WHITE);
            assert_eq!(tray(look(voice, false)).at(SIDE - 7, 1), CLEAR);
            assert_eq!(
                dotted.at(4, SIDE - 4),
                tray(look(voice, false)).at(4, SIDE - 4)
            );
        }
    }

    /// F354: a number, "99+" (wider), a dot alone, nothing.
    #[test]
    fn the_badge_writes_its_label() {
        assert_eq!(badge(Badge::Nothing), None);
        let dot = badge(Badge::Dot).expect("dot");
        assert_eq!(dot.at(MIDDLE, MIDDLE), RED);
        assert_eq!(white_pixels(&dot), 0);
        let three = badge(Badge::Count(3)).expect("three");
        let many = badge(Badge::Count(250)).expect("99+");
        assert!(white_pixels(&three) > 0);
        assert!(white_pixels(&many) > white_pixels(&three));
        assert_eq!(many, badge(Badge::Count(100)).expect("99+"));
        assert_ne!(three, badge(Badge::Count(4)).expect("four"));
    }

    #[test]
    fn every_label_character_has_a_glyph() {
        for character in "0123456789+".chars() {
            assert!(glyph(character).is_some(), "{character}");
        }
    }
}
