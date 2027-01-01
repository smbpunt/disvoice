//! Colors the backdrop takes, and the contrast of a pair laid on them.

use super::ImageTones;
use super::pairs::Pair;
use crate::color::{Color, Rgb};
use crate::key::ColorKey;
use crate::theme::{Anchor, BackdropImage, Blob, Theme};

/// Red, green and blue from 0 to 1.
pub(super) type Shade = [f64; 3];

/// Smallest window of the client, in points.
const SMALLEST_WINDOW: (i32, i32) = (860, 600);

pub(super) fn shade(color: Rgb) -> Shade {
    color.components().map(|part| f64::from(part) / 255.0)
}

/// `color` laid on `below`.
pub(super) fn over(color: Color, below: Shade) -> Shade {
    mix(color, f64::from(color.opacity.get()) / 100.0, below)
}

fn mix(color: Color, opacity: f64, below: Shade) -> Shade {
    let top = shade(color.rgb);
    std::array::from_fn(|part| top[part] * opacity + below[part] * (1.0 - opacity))
}

/// Extreme colors of the backdrop, in each state it is shown: always without
/// its image, which may not come, then with it.
pub(super) fn scenes(theme: &Theme, image: Option<ImageTones>) -> Vec<Vec<Shade>> {
    let bare = vec![shade(theme.colors.get(ColorKey::Background).rgb)];
    let image = theme.backdrop.image.as_ref().zip(image);
    let mut scenes = vec![bare];
    scenes.extend(image.map(|(image, tones)| under_veil(image, tones)));
    scenes
        .into_iter()
        .map(|base| with_vignette(theme, with_blobs(&theme.backdrop.blobs, base)))
        .collect()
}

fn under_veil(image: &BackdropImage, tones: ImageTones) -> Vec<Shade> {
    [tones.lightest, tones.darkest]
        .map(|tone| over(image.veil, shade(tone)))
        .to_vec()
}

/// Every color of `base`, bare and under each stop of the blobs, one over the
/// other for those that can meet. Four blobs of three stops give 256 colors
/// for each one of `base`, no more.
fn with_blobs(blobs: &[Blob], base: Vec<Shade>) -> Vec<Shade> {
    // Each color with the ranks of the blobs over it.
    let mut shades: Vec<(Shade, Vec<usize>)> =
        base.into_iter().map(|shade| (shade, Vec::new())).collect();
    for (rank, blob) in blobs.iter().enumerate() {
        let mut covered = Vec::new();
        for (below, under) in &shades {
            if under.iter().any(|other| !meet(&blobs[*other], blob)) {
                continue;
            }
            let mut ranks = under.clone();
            ranks.push(rank);
            covered.extend(blob.stops.get().map(|stop| {
                let opacity = f64::from(stop.color.opacity.get()) / 100.0;
                let opacity = opacity * f64::from(blob.opacity.get()) / 100.0;
                (mix(stop.color, opacity, *below), ranks.clone())
            }));
        }
        shades.extend(covered);
    }
    shades.into_iter().map(|(shade, _)| shade).collect()
}

fn with_vignette(theme: &Theme, shades: Vec<Shade>) -> Vec<Shade> {
    let vignette = theme.backdrop.vignette;
    if vignette.opacity.get() == 0 {
        return shades;
    }
    let edges: Vec<Shade> = shades.iter().map(|shade| over(vignette, *shade)).collect();
    [shades, edges].concat()
}

/// Can two blobs cover the same place in some window, blur and movement
/// included?
fn meet(a: &Blob, b: &Blob) -> bool {
    let ((ax, ay), (bx, by)) = (extents(a), extents(b));
    ax.meets(&bx) && ay.meets(&by)
}

/// Place of a blob on an axis, in half points for those that are centered.
struct Extent {
    /// Start in the smallest window.
    start: i32,
    length: i32,
    /// How far the start moves when the window grows by a point.
    slope: i32,
}

impl Extent {
    /// Is there a window where the two overlap? As it grows, the gap between
    /// their starts stays, or goes one way without end.
    fn meets(&self, other: &Self) -> bool {
        let gap = self.start - other.start;
        let before = gap < other.length;
        let after = -gap < self.length;
        match self.slope - other.slope {
            0 => before && after,
            1.. => before,
            _ => after,
        }
    }
}

/// Place of a blob, across then down.
fn extents(blob: &Blob) -> (Extent, Extent) {
    // A blur reaches three times its deviation.
    let margin = 3 * blob.blur.get() + blob.drift.get();
    let (width, height) = (blob.width.get(), blob.height.get());
    let (x, y) = (blob.x.get(), blob.y.get());
    let (window_width, window_height) = SMALLEST_WINDOW;
    let extent = |doubled: i32, length: i32, slope: i32| Extent {
        start: doubled - 2 * margin,
        length: 2 * (length + 2 * margin),
        slope,
    };
    let left = extent(2 * x, width, 0);
    let right = extent(2 * (window_width - x - width), width, 2);
    let center = extent(window_width - width + 2 * x, width, 1);
    let top = extent(2 * y, height, 0);
    let bottom = extent(2 * (window_height - y - height), height, 2);
    match blob.anchor {
        Anchor::TopLeft => (left, top),
        Anchor::TopRight => (right, top),
        Anchor::BottomLeft => (left, bottom),
        Anchor::BottomRight => (right, bottom),
        Anchor::TopCenter => (center, top),
        Anchor::BottomCenter => (center, bottom),
    }
}

/// Worst contrast of a pair in all the scenes.
pub(super) fn worst(pair: &Pair, scenes: &[Vec<Shade>]) -> f64 {
    let ratios = scenes.iter().map(|scene| in_scene(pair, scene));
    ratios.fold(f64::INFINITY, f64::min)
}

fn in_scene(pair: &Pair, scene: &[Shade]) -> f64 {
    let mut worst = f64::INFINITY;
    let (mut lighter, mut darker) = (false, false);
    for backdrop in scene {
        let lay = |below: Shade, color: &Color| over(*color, below);
        let ground = pair.layers.iter().fold(*backdrop, lay);
        let ink = luminance(over(pair.ink, ground));
        let ground = luminance(ground);
        lighter |= ink >= ground;
        darker |= ink <= ground;
        worst = worst.min(ratio(ink, ground));
    }
    if lighter && darker { 1.0 } else { worst }
}

pub(super) fn ratio(a: f64, b: f64) -> f64 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub(super) fn luminance(shade: Shade) -> f64 {
    weigh(shade.map(linear))
}

/// Light a component gives, from 0 to 1.
pub(super) fn linear(part: f64) -> f64 {
    if part <= 0.039_28 {
        part / 12.92
    } else {
        ((part + 0.055) / 1.055).powf(2.4)
    }
}

/// Luminance of three linear components.
pub(super) fn weigh([red, green, blue]: Shade) -> f64 {
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}
