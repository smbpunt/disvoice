//! Colors by their lightness, chroma and hue as the eye tells them apart
//! (OKLCH, by Björn Ottosson): two of the same lightness look as light.

use crate::color::Rgb;

/// Halvings of the chroma that brings a color back into the screen's.
const HALVINGS: u32 = 10;

/// The screen color of this lightness (0 to 1), chroma and hue (degrees); one
/// that no screen shows loses what chroma it has to.
pub(crate) fn rgb(lightness: f64, chroma: f64, hue: f64) -> Rgb {
    let whole = linear(lightness, chroma, hue);
    if shows(whole) {
        return encoded(whole);
    }
    let (mut least, mut most) = (0.0, chroma);
    for _ in 0..HALVINGS {
        let middle = (least + most) / 2.0;
        if shows(linear(lightness, middle, hue)) {
            least = middle;
        } else {
            most = middle;
        }
    }
    encoded(linear(lightness, least, hue))
}

/// Linear red, green and blue, outside 0 to 1 for what no screen shows.
fn linear(lightness: f64, chroma: f64, hue: f64) -> [f64; 3] {
    let (sin, cos) = hue.to_radians().sin_cos();
    let (a, b) = (chroma * cos, chroma * sin);
    let long = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let medium = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let short = (lightness - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    [
        4.076_741_662_1 * long - 3.307_711_591_3 * medium + 0.230_969_929_2 * short,
        -1.268_438_004_6 * long + 2.609_757_401_1 * medium - 0.341_319_396_5 * short,
        -0.004_196_086_3 * long - 0.703_418_614_7 * medium + 1.707_614_700_9 * short,
    ]
}

fn shows(color: [f64; 3]) -> bool {
    color.iter().all(|part| (-0.000_1..=1.000_1).contains(part))
}

fn encoded(color: [f64; 3]) -> Rgb {
    let [red, green, blue] = color.map(|part| {
        let part = part.clamp(0.0, 1.0);
        let part = if part <= 0.003_130_8 {
            part * 12.92
        } else {
            1.055 * part.powf(1.0 / 2.4) - 0.055
        };
        (part * 255.0).round() as u8
    });
    Rgb::new(red, green, blue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_known_colors_come_back() {
        for (color, expected) in [
            ((0.0, 0.0, 0.0), 0x00_00_00),
            ((1.0, 0.0, 0.0), 0xFF_FF_FF),
            ((0.627_955, 0.257_683, 29.233_9), 0xFF_00_00),
            ((0.452_014, 0.313_214, 264.052), 0x00_00_FF),
        ] {
            let (lightness, chroma, hue) = color;
            assert_eq!(rgb(lightness, chroma, hue).hex(), expected, "{color:?}");
        }
    }

    /// The lightness stays, the chroma gives way.
    #[test]
    fn a_color_no_screen_shows_is_paler() {
        assert_eq!(rgb(1.0, 0.3, 120.0).hex(), 0xFF_FF_FF);
        let [red, green, blue] = rgb(0.9, 0.4, 264.0).components();
        assert!(blue > red && blue > green && red > 150, "{red} {green}");
    }
}
