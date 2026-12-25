//! The blobs of a theme: elliptical gradients with three stops
//! (`radial-gradient(closest-side, …)` of the mockup), blurred
//! (`filter: blur(…)`), more or less opaque. Their places and colors come
//! from the theme (F493); their movement is in `drift.rs`.

use disvoice_theme::{Anchor, Blob, Stop};

use super::{channels, to_byte};

/// Points per texel of the blobs: the interface stretches them.
pub const BLOB_STEP: f32 = 8.0;

/// Size of a blob as the calculation takes it, in points.
struct Shape {
    width: f32,
    height: f32,
    /// Standard deviation of the blur; 0 is no blur at all.
    sigma: f32,
    /// Margin around the blob, so that its blur is not cut off (3 σ).
    margin: f32,
}

impl Shape {
    fn of(blob: &Blob) -> Self {
        let sigma = blob.blur.get() as f32;
        Self {
            width: blob.width.get() as f32,
            height: blob.height.get() as f32,
            sigma,
            margin: 3.0 * sigma,
        }
    }
}

/// Rectangle in points, relative to the top left corner of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlobRect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

/// Image of a blob, ready to stretch.
#[derive(Debug, Clone, PartialEq)]
pub struct BlobImage {
    /// Texels across.
    pub width: u32,
    /// Texels down.
    pub height: u32,
    /// BGRA pixels with straight alpha, row by row.
    pub bgra: Vec<u8>,
    pub(super) blob: Blob,
}

impl BlobImage {
    /// Rectangle of the whole image for a window of `width` × `height`
    /// points: the blob and its blur margin, one texel every
    /// [`BLOB_STEP`] points.
    pub fn rect(&self, width: f32, height: f32) -> BlobRect {
        let shape = Shape::of(&self.blob);
        let (x, y) = (self.blob.x.get() as f32, self.blob.y.get() as f32);
        let right = width - x - shape.width;
        let bottom = height - y - shape.height;
        let center = (width - shape.width) / 2.0 + x;
        let (x, y) = match self.blob.anchor {
            Anchor::TopLeft => (x, y),
            Anchor::TopRight => (right, y),
            Anchor::BottomLeft => (x, bottom),
            Anchor::BottomRight => (right, bottom),
            Anchor::TopCenter => (center, y),
            Anchor::BottomCenter => (center, bottom),
        };
        BlobRect {
            x: x - shape.margin,
            y: y - shape.margin,
            width: self.width as f32 * BLOB_STEP,
            height: self.height as f32 * BLOB_STEP,
        }
    }

    /// Part to show of [`Self::rect`], pulled in by half a texel: GPUI's atlas
    /// has no margin, and the edge of a stretched image would otherwise take
    /// the color of its neighbor.
    pub fn content(&self, width: f32, height: f32) -> BlobRect {
        let rect = self.rect(width, height);
        let half = BLOB_STEP / 2.0;
        BlobRect {
            x: rect.x + half,
            y: rect.y + half,
            width: rect.width - BLOB_STEP,
            height: rect.height - BLOB_STEP,
        }
    }
}

/// Images of the blobs of a theme, in its order.
pub fn blob_images(blobs: &[Blob]) -> Vec<BlobImage> {
    blobs.iter().map(|blob| blob_image(*blob)).collect()
}

fn blob_image(blob: Blob) -> BlobImage {
    let shape = Shape::of(&blob);
    let stops = blob.stops.get();
    let width = ((shape.width + 2.0 * shape.margin) / BLOB_STEP).ceil() as usize;
    let height = ((shape.height + 2.0 * shape.margin) / BLOB_STEP).ceil() as usize;
    let mut texels = gradient(&shape, &stops, width, height);
    if shape.sigma > 0.0 {
        blur(&mut texels, width, height, shape.sigma / BLOB_STEP);
    }
    let opacity = blob.opacity.fraction();
    let fallback = channels(stops[1].color.rgb);
    let mut bgra = Vec::with_capacity(texels.len() * 4);
    for [r, g, b, a] in texels {
        let a = a * opacity;
        // Straight alpha: color divided by the opacity (premultiplied by the
        // gradient and the blur), that of the second stop where there is nothing.
        let rgb = if a > 1.0 / 512.0 {
            [r, g, b].map(|c| c * opacity / a)
        } else {
            fallback
        };
        bgra.extend_from_slice(&[
            to_byte(rgb[2]),
            to_byte(rgb[1]),
            to_byte(rgb[0]),
            to_byte(a),
        ]);
    }
    BlobImage {
        width: width as u32,
        height: height as u32,
        bgra,
        blob,
    }
}

/// Elliptical gradient, premultiplied, at the center of each texel.
fn gradient(shape: &Shape, stops: &[Stop; 3], width: usize, height: usize) -> Vec<[f32; 4]> {
    let (rx, ry) = (shape.width / 2.0, shape.height / 2.0);
    let mut texels = Vec::with_capacity(width * height);
    for j in 0..height {
        let y = -shape.margin + (j as f32 + 0.5) * BLOB_STEP - ry;
        for i in 0..width {
            let x = -shape.margin + (i as f32 + 0.5) * BLOB_STEP - rx;
            let t = ((x / rx).powi(2) + (y / ry).powi(2)).sqrt();
            texels.push(premultiplied(stops, t));
        }
    }
    texels
}

/// Premultiplied color of the gradient at distance `t` from the center.
fn premultiplied(stops: &[Stop; 3], t: f32) -> [f32; 4] {
    let premultiply = |stop: &Stop| {
        let [r, g, b] = channels(stop.color.rgb);
        let alpha = stop.color.opacity.fraction();
        [r * alpha, g * alpha, b * alpha, alpha]
    };
    let [first, middle, last] = stops;
    let (from, to) = if t < first.at.fraction() {
        return premultiply(first);
    } else if t <= middle.at.fraction() {
        (first, middle)
    } else if t < last.at.fraction() {
        (middle, last)
    } else {
        return [0.0; 4];
    };
    let start = from.at.fraction();
    let f = (t - start) / (to.at.fraction() - start);
    let (a, b) = (premultiply(from), premultiply(to));
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f)
}

/// Separable Gaussian blur, transparent edges.
fn blur(texels: &mut [[f32; 4]], width: usize, height: usize, sigma: f32) {
    let radius = (3.0 * sigma).ceil() as isize;
    let weights: Vec<f32> = (-radius..=radius)
        .map(|k| (-((k * k) as f32) / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f32 = weights.iter().sum();
    let kernel: Vec<f32> = weights.iter().map(|w| w / total).collect();
    let mut pass = vec![[0.0f32; 4]; texels.len()];
    blur_pass(texels, &mut pass, (width, height), &kernel, (1, 0));
    blur_pass(&pass, texels, (width, height), &kernel, (0, 1));
}

/// One pass of the blur, in direction `(dx, dy)`.
fn blur_pass(
    source: &[[f32; 4]],
    target: &mut [[f32; 4]],
    (width, height): (usize, usize),
    kernel: &[f32],
    (dx, dy): (isize, isize),
) {
    let radius = (kernel.len() / 2) as isize;
    for j in 0..height {
        for i in 0..width {
            let mut sum = [0.0f32; 4];
            for (k, weight) in kernel.iter().enumerate() {
                let offset = k as isize - radius;
                let (x, y) = (i as isize + offset * dx, j as isize + offset * dy);
                if x < 0 || y < 0 || x >= width as isize || y >= height as isize {
                    continue;
                }
                let texel = source[y as usize * width + x as usize];
                for c in 0..4 {
                    sum[c] += texel[c] * weight;
                }
            }
            target[j * width + i] = sum;
        }
    }
}

#[cfg(test)]
mod tests {
    use disvoice_theme::BuiltIn;

    use super::*;

    /// Margin of the blobs of "Light" and "Dark", blurred over 30 points.
    const BLUR_MARGIN: f32 = 90.0;

    fn images(theme: BuiltIn) -> Vec<BlobImage> {
        blob_images(&blobs(theme))
    }

    fn blobs(theme: BuiltIn) -> Vec<Blob> {
        theme.theme().unwrap().backdrop.blobs
    }

    /// Blob of a theme file changed by `change`.
    fn changed(change: (&str, &str)) -> Blob {
        let source = BuiltIn::Dark.source();
        assert!(source.contains(change.0), "{change:?}");
        let file = source
            .replacen("name = \"Dark\"", "name = \"Test\"", 1)
            .replacen(change.0, change.1, 1);
        disvoice_theme::Theme::parse(file.as_bytes())
            .unwrap()
            .backdrop
            .blobs[0]
    }

    /// Color (R, G, B) and opacity of the texel covering the point `(x, y)`
    /// of the window.
    fn texel_at(image: &BlobImage, window: (f32, f32), x: f32, y: f32) -> ([u8; 3], u8) {
        let rect = image.rect(window.0, window.1);
        let i = ((x - rect.x) / BLOB_STEP) as usize;
        let j = ((y - rect.y) / BLOB_STEP) as usize;
        let at = (j * image.width as usize + i) * 4;
        let p = &image.bgra[at..at + 4];
        ([p[2], p[1], p[0]], p[3])
    }

    #[test]
    fn blobs_sit_where_the_mockup_puts_them() {
        let [coral, periwinkle] =
            <[BlobImage; 2]>::try_from(images(BuiltIn::Light)).expect("two blobs");
        // 1440 × 900 window: coral at 180 points from the right edge (outside
        // the window), 260 above; periwinkle at 260 to the left, 200 below.
        let rect = coral.rect(1440.0, 900.0);
        assert_eq!(rect.x + BLUR_MARGIN, 1440.0 + 180.0 - 980.0);
        assert_eq!(rect.y + BLUR_MARGIN, -260.0);
        let rect = periwinkle.rect(1440.0, 900.0);
        assert_eq!(rect.x + BLUR_MARGIN, -260.0);
        assert_eq!(rect.y + BLUR_MARGIN, 900.0 + 200.0 - 640.0);
        // The window size moves the blobs without changing the image.
        let wide = coral.rect(2560.0, 1440.0);
        assert_eq!(wide.width, coral.rect(1440.0, 900.0).width);
        assert!(rect.width >= 1000.0 + 2.0 * BLUR_MARGIN);
    }

    #[test]
    fn blob_centres_have_the_mockup_colours() {
        let window = (1440.0, 900.0);
        let centres = [
            (1440.0 + 180.0 - 490.0, -260.0 + 360.0),
            (-260.0 + 500.0, 900.0 + 200.0 - 320.0),
        ];
        let expected = [([0xF0, 0x80, 0x60], 0.75), ([0x96, 0xA5, 0xE6], 0.6)];
        for (theme, opacity) in [(BuiltIn::Light, 1.0), (BuiltIn::Dark, 0.5)] {
            let images = images(theme);
            for ((image, (x, y)), (color, alpha)) in images.iter().zip(centres).zip(expected) {
                let (rgb, a) = texel_at(image, window, x, y);
                for (got, want) in rgb.iter().zip(color) {
                    assert!(got.abs_diff(want) <= 6, "{theme:?} {rgb:?} {color:?}");
                }
                // The blur lowers the center a little: 8% difference at most.
                let want = alpha * opacity * 255.0;
                assert!(
                    (f32::from(a) - want).abs() <= want * 0.08,
                    "{theme:?} {a} {want}"
                );
            }
        }
    }

    #[test]
    fn blob_edges_are_transparent() {
        for image in images(BuiltIn::Light) {
            let (w, h) = (image.width as usize, image.height as usize);
            let alpha = |i: usize, j: usize| image.bgra[(j * w + i) * 4 + 3];
            for i in 0..w {
                assert!(alpha(i, 0) <= 1 && alpha(i, h - 1) <= 1);
            }
            for j in 0..h {
                assert!(alpha(0, j) <= 1 && alpha(w - 1, j) <= 1);
            }
        }
    }

    #[test]
    fn content_is_inset_by_half_a_texel() {
        let images = images(BuiltIn::Dark);
        let rect = images[0].rect(1000.0, 800.0);
        let content = images[0].content(1000.0, 800.0);
        assert_eq!(content.x - rect.x, BLOB_STEP / 2.0);
        assert_eq!(content.y - rect.y, BLOB_STEP / 2.0);
        assert_eq!(rect.width - content.width, BLOB_STEP);
        assert_eq!(rect.height - content.height, BLOB_STEP);
    }

    #[test]
    fn a_blob_follows_its_anchor() {
        // 980 × 720 blob, x = -180 and y = -260, in a 1440 × 900 window.
        let places = [
            ("top_left", (-180.0, -260.0)),
            ("top_right", (640.0, -260.0)),
            ("bottom_left", (-180.0, 440.0)),
            ("bottom_right", (640.0, 440.0)),
            ("top_center", (50.0, -260.0)),
            ("bottom_center", (50.0, 440.0)),
        ];
        for (anchor, (x, y)) in places {
            let blob = changed(("\"top_right\"", &format!("\"{anchor}\"")));
            let rect = blob_image(blob).rect(1440.0, 900.0);
            assert_eq!(rect.x + BLUR_MARGIN, x, "{anchor}");
            assert_eq!(rect.y + BLUR_MARGIN, y, "{anchor}");
        }
    }

    /// A blur of 0 is no blur: no margin, and the gradient as it is.
    #[test]
    fn a_blob_without_blur_is_its_gradient() {
        let image = blob_image(changed(("50\nblur = 30", "50\nblur = 0")));
        assert_eq!((image.width, image.height), (980_u32.div_ceil(8), 90));
        let rect = image.rect(1440.0, 900.0);
        assert_eq!((rect.x, rect.y), (640.0, -260.0));
        let ([r, g, b], a) = texel_at(&image, (1440.0, 900.0), 640.0 + 490.0, 100.0);
        assert!(r.abs_diff(0xF0) <= 3 && g.abs_diff(0x80) <= 3 && b.abs_diff(0x60) <= 3);
        assert!((f32::from(a) - 0.375 * 255.0).abs() <= 3.0, "{a}");
    }

    /// Before the first stop, its color; after the last one, nothing.
    #[test]
    fn a_gradient_starts_at_its_first_stop() {
        let stops = changed(("at = 0 }", "at = 40 }")).stops.get();
        let center = premultiplied(&stops, 0.0);
        assert_eq!(center[3], 0.75);
        assert_eq!(center, premultiplied(&stops, 0.4));
        assert_eq!(premultiplied(&stops, 1.0), [0.0; 4]);
    }
}
