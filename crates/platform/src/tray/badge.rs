//! The picture of the taskbar badge (F354, T116), which Windows has no text
//! for: the number, "99+" or a dot on a red disc. Pure pixels, tested on
//! every system; `badge/windows.rs` shows it.

use disvoice_client_core::desktop::Badge;

use super::canvas::{Picture, Pixel};

/// Side of the picture, in pixels: the system scales it to the overlay's
/// size.
const SIDE: usize = 32;

const WHITE: Pixel = [255, 255, 255, 255];
const RED: Pixel = [220, 50, 50, 255];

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
    let mut picture = Picture::clear(SIDE);
    match badge {
        Badge::Nothing => return None,
        Badge::Dot => disc(&mut picture, SIDE as f32 / 4.0),
        Badge::Count(_) => {
            disc(&mut picture, SIDE as f32 / 2.0);
            write(&mut picture, &label);
        }
    }
    Some(picture)
}

/// Red disc of `radius` in the middle.
fn disc(picture: &mut Picture, radius: f32) {
    let middle = SIDE as f32 / 2.0;
    for y in 0..SIDE {
        for x in 0..SIDE {
            if (x as f32 + 0.5 - middle).hypot(y as f32 + 0.5 - middle) <= radius {
                picture.set(x, y, RED);
            }
        }
    }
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

    fn white_pixels(picture: &Picture) -> usize {
        picture
            .pixels()
            .iter()
            .filter(|&&pixel| pixel == WHITE)
            .count()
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
