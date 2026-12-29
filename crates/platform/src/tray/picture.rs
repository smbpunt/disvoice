//! The images of the icon near the clock (F351), the same on macOS and on
//! Windows: a plain circle per voice state, and the logo out of voice.
//! Drawn at the size the system asks for, with smooth edges. Pure pixels,
//! tested on every system; `macos.rs` and `windows/icon.rs` hand them over.
//!
//! The four colours are nearly as light as one another, each being readable
//! on a light and on a dark bar: the shapes tell the states apart for who
//! does not see the colours.

use disvoice_client_core::desktop::TrayVoice;

use super::canvas::{Colour, Picture};

const GREEN: Colour = [0x00, 0x97, 0x6E];
const ORANGE: Colour = [0xD5, 0x5E, 0x00];
const RED: Colour = [0xD1, 0x34, 0x4B];
/// The logo where the bar's own colour is not known (Windows, the icon of
/// the exe missing): readable on both bars, as the circles are.
#[cfg(any(windows, test))]
pub(crate) const GREY: Colour = [0x76, 0x76, 0x76];

/// A disc, or a ring; lengths as shares of the picture's side.
struct Circle {
    colour: Colour,
    radius: f32,
    /// Radius of the hole, 0 for a disc.
    hole: f32,
}

/// Radius of the large disc and of both rings.
const LARGE: f32 = 0.46;

/// The circle of `voice`; `None` out of voice, where the logo shows.
fn shape(voice: TrayVoice) -> Option<Circle> {
    let (colour, radius, hole) = match voice {
        TrayVoice::OutOfVoice => return None,
        TrayVoice::Speaking => (GREEN, LARGE, 0.0),
        TrayVoice::InVoice => (GREEN, LARGE, LARGE - 0.12),
        TrayVoice::MicMuted => (ORANGE, LARGE, LARGE - 0.25),
        TrayVoice::SoundMuted => (RED, 0.25, 0.0),
    };
    Some(Circle {
        colour,
        radius,
        hole,
    })
}

/// The circle of my voice state, `side` pixels wide: large green disc while
/// I speak, thin green ring while I do not, thick orange ring with the
/// microphone muted, small red disc with the sound muted. `None` out of
/// voice: the icon is then Disvoice's own.
pub(crate) fn circle(voice: TrayVoice, side: usize) -> Option<Picture> {
    let circle = shape(voice)?;
    let unit = side as f32;
    let middle = unit / 2.0;
    Some(Picture::shape(side, circle.colour, |x, y| {
        let distance = (x - middle).hypot(y - middle);
        let disc = covered(distance - circle.radius * unit);
        if circle.hole > 0.0 {
            disc.min(1.0 - covered(distance - circle.hole * unit))
        } else {
            disc
        }
    }))
}

/// The three bars of the logo, in the 30-unit square of
/// `crates/client/assets/logo`: middle of the bar, top and bottom of the
/// axis its rounded ends turn around, `BAR` from the edges.
const BARS: [(f32, f32, f32); 3] = [(5.0, 13.0, 17.0), (12.0, 8.0, 22.0), (19.0, 11.0, 19.0)];
/// Half the width of a bar.
const BAR: f32 = 2.0;
/// The dot of the logo: its centre and its radius.
const DOT: (f32, f32, f32) = (25.5, 15.0, 2.5);
/// The part of that square the picture shows: the middle of the logo, and
/// its width (25) with a thin margin.
const MIDDLE: (f32, f32) = (15.5, 15.0);
const SPAN: f32 = 26.5;

/// The logo of Disvoice in one colour, `side` pixels wide.
pub(crate) fn logo(side: usize, colour: Colour) -> Picture {
    let scale = side as f32 / SPAN;
    let middle = side as f32 / 2.0;
    Picture::shape(side, colour, |x, y| {
        let (x, y) = (
            (x - middle) / scale + MIDDLE.0,
            (y - middle) / scale + MIDDLE.1,
        );
        let bars = BARS.map(|(axis, top, bottom)| (x - axis).hypot(y - y.clamp(top, bottom)) - BAR);
        let dot = (x - DOT.0).hypot(y - DOT.1) - DOT.2;
        covered(bars.into_iter().fold(dot, f32::min) * scale)
    })
}

/// How much of a pixel a shape covers, its edge `outside` pixels before the
/// pixel's centre (negative inside the shape).
fn covered(outside: f32) -> f32 {
    (0.5 - outside).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A light and a dark bar (taskbar of Windows 11; the menu bar of macOS
    /// is close to them).
    const BARS_BEHIND: [Colour; 2] = [[0xF3, 0xF3, 0xF3], [0x20, 0x20, 0x20]];
    /// The sizes asked for: 100, 125, 150 and 200 % on Windows (16 to 32),
    /// both densities of macOS (16 and 32).
    const SIDES: [usize; 4] = [16, 20, 24, 32];
    const CIRCLES: [TrayVoice; 4] = [
        TrayVoice::Speaking,
        TrayVoice::InVoice,
        TrayVoice::MicMuted,
        TrayVoice::SoundMuted,
    ];

    fn drawn(side: usize) -> Vec<(String, Picture)> {
        let mut pictures: Vec<_> = CIRCLES
            .iter()
            .map(|&voice| (format!("{voice:?}"), circle(voice, side).expect("circle")))
            .collect();
        pictures.push(("logo".to_owned(), logo(side, GREY)));
        pictures
    }

    /// Relative luminance (WCAG 2).
    fn luminance(colour: Colour) -> f32 {
        let [red, green, blue] = colour.map(|channel| {
            let channel = f32::from(channel) / 255.0;
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    }

    fn contrast(one: Colour, other: Colour) -> f32 {
        let (one, other) = (luminance(one) + 0.05, luminance(other) + 0.05);
        one.max(other) / one.min(other)
    }

    /// The grey, from 0 to 1, of each pixel of `picture` over `bar`.
    fn greys(picture: &Picture, bar: Colour) -> Vec<f32> {
        picture
            .pixels()
            .iter()
            .map(|&[red, green, blue, alpha]| {
                let share = f32::from(alpha) / 255.0;
                let over = |ink: u8, bar: u8| {
                    (f32::from(ink) * share + f32::from(bar) * (1.0 - share)).round() as u8
                };
                let mixed = [over(red, bar[0]), over(green, bar[1]), over(blue, bar[2])];
                luminance(mixed).powf(1.0 / 2.2)
            })
            .collect()
    }

    /// F351: a circle in voice, the logo out of voice.
    #[test]
    fn only_out_of_voice_has_no_circle() {
        assert_eq!(circle(TrayVoice::OutOfVoice, 16), None);
        for side in SIDES {
            for (name, picture) in drawn(side) {
                assert_eq!(picture.side(), side, "{name}");
                assert_eq!(picture.bgra().len(), side * side * 4, "{name}");
            }
        }
    }

    /// F351: seen without its colours, no image passes for another: a tenth
    /// of the pixels at least are clearly lighter or darker.
    #[test]
    fn the_images_differ_in_shades_of_grey() {
        for side in SIDES {
            let pictures = drawn(side);
            for bar in BARS_BEHIND {
                for (index, (name, one)) in pictures.iter().enumerate() {
                    for (other_name, other) in &pictures[index + 1..] {
                        let differing = greys(one, bar)
                            .iter()
                            .zip(greys(other, bar))
                            .filter(|(one, other)| (*one - other).abs() > 0.2)
                            .count();
                        assert!(
                            differing * 10 >= side * side,
                            "{name} and {other_name} at {side}: {differing} pixels"
                        );
                    }
                }
            }
        }
    }

    /// F351: 3 to 1 at least on a light and on a dark bar, on pixels fully
    /// covered at every size: smoothing alone would make a thin ring pale.
    #[test]
    fn every_image_stands_out_of_both_bars() {
        for side in SIDES {
            for (name, picture) in drawn(side) {
                let full: Vec<Colour> = picture
                    .pixels()
                    .iter()
                    .filter(|pixel| pixel[3] == 255)
                    .map(|&[red, green, blue, _]| [red, green, blue])
                    .collect();
                assert!(full.len() >= side, "{name} at {side}: {}", full.len());
                for colour in full {
                    for bar in BARS_BEHIND {
                        let ratio = contrast(colour, bar);
                        assert!(ratio >= 3.0, "{name} on {bar:02X?}: {ratio}");
                    }
                }
            }
        }
    }

    /// F351, X146: large disc, thin ring, thick ring, small disc.
    #[test]
    fn each_circle_has_its_shape() {
        let side = 32;
        let row = |voice| {
            let picture = circle(voice, side).expect("circle");
            [2, 6, 9, 16].map(|x| picture.at(x, side / 2)[3] == 255)
        };
        assert_eq!(row(TrayVoice::Speaking), [true, true, true, true]);
        assert_eq!(row(TrayVoice::InVoice), [true, false, false, false]);
        assert_eq!(row(TrayVoice::MicMuted), [true, true, false, false]);
        assert_eq!(row(TrayVoice::SoundMuted), [false, false, true, true]);
    }

    /// F351: three bars and a dot, apart from one another even at the
    /// smallest size.
    #[test]
    fn the_logo_keeps_its_bars_and_its_dot_apart() {
        for side in SIDES {
            let picture = logo(side, GREY);
            let middle: Vec<bool> = (0..side)
                .map(|x| picture.at(x, side / 2)[3] > 127)
                .collect();
            let strokes = middle.windows(2).filter(|pair| !pair[0] && pair[1]).count()
                + usize::from(middle[0]);
            assert_eq!(strokes, 4, "at {side}: {middle:?}");
        }
    }
}
