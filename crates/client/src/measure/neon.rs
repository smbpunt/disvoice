//! T188, throwaway: the backdrop of "Neon", its blob drifting on a timer.
//! The blob is computed once at one texel every 8 points; each step only
//! moves its rectangle. The timer exists only while the backdrop moves.

use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use gpui::{
    Bounds, ContentMask, Context, Corners, Global, IntoElement, ParentElement as _, Pixels, Render,
    RenderImage, Rgba, Styled as _, Subscription, Task, Window, canvas, div, fill, point, px, size,
};
use image::{Frame, RgbaImage};

use super::proto::COUNTS;

/// What drives the backdrop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Drive {
    Fixed,
    /// A timer, `fps` steps a second, each redraws.
    Timer(f32),
    /// The same, a step redraws only if the blob moved by a device pixel.
    Snapped(f32),
    /// `request_animation_frame`, at the pace of the screen.
    Screen,
}

/// How the lines are painted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Lines {
    None,
    /// A quad each, each at its own depth.
    Quads,
    /// The same, the whole backdrop in one layer.
    Layer,
    /// One picture stretched across, the whole backdrop in one layer.
    Strip,
}

/// The backdrop asked for, and its picture.
#[derive(Clone)]
pub(crate) struct Wanted {
    pub(crate) drive: Drive,
    pub(crate) picture: Option<Arc<RenderImage>>,
    pub(crate) lines: Lines,
}

impl Global for Wanted {}

/// Blob of "Neon", in points.
const BLOB: (f32, f32) = (820., 560.);
const TOP: f32 = -260.;
const RIGHT: f32 = -120.;
const COLOR: [u8; 3] = [0xF2, 0xD5, 0x4B];
const ALPHA: f32 = 0.14;
const SIGMA: f32 = 20.;
const MARGIN: f32 = 3. * SIGMA;
const TEXEL: f32 = 8.;
/// The drift: 40 points from end to end, in 24 seconds.
const REACH: f32 = 20.;
const PERIOD: f32 = 24.;
/// Lines of the pattern.
const LINE_STEP: f32 = 4.;

/// Offset of the blob after `moved` of accumulated movement: 0 at first.
pub(crate) fn drift(moved: Duration) -> (f32, f32) {
    let turn = (moved.as_secs_f64() / f64::from(PERIOD)).fract() as f32 * TAU;
    (REACH * turn.sin(), REACH * 0.6 * (1. - turn.cos()))
}

/// Accumulated movement: stops while the backdrop does.
#[derive(Default)]
struct Clock {
    moved: Duration,
    since: Option<Instant>,
}

impl Clock {
    fn now(&self) -> Duration {
        self.moved + self.since.map_or(Duration::ZERO, |since| since.elapsed())
    }

    fn run(&mut self, runs: bool) {
        self.moved = self.now();
        self.since = runs.then(Instant::now);
    }
}

pub(crate) struct Neon {
    blob: Arc<RenderImage>,
    drive: Drive,
    active: bool,
    clock: Clock,
    timer: Option<Task<()>>,
    picture: Option<Arc<RenderImage>>,
    scale: f32,
    drawn: (i32, i32),
    lines: Lines,
    strip: Arc<RenderImage>,
    _subscriptions: [Subscription; 2],
}

impl Neon {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let wanted = cx.observe_global_in::<Wanted>(window, |this, window, cx| {
            let wanted = cx.global::<Wanted>().clone();
            let same = match (&this.picture, &wanted.picture) {
                (Some(old), Some(new)) => Arc::ptr_eq(old, new),
                (None, None) => true,
                _ => false,
            };
            if !same {
                // Leaves the atlas once, and the backdrop is redrawn in the
                // same turn.
                if let Some(old) = std::mem::replace(&mut this.picture, wanted.picture) {
                    let _ = window.drop_image(old);
                }
            }
            this.drive = wanted.drive;
            this.lines = wanted.lines;
            this.follow(cx);
            cx.notify();
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            this.active = window.is_window_active();
            this.follow(cx);
        });
        Self {
            blob: blob(),
            drive: Drive::Fixed,
            active: window.is_window_active(),
            clock: Clock::default(),
            timer: None,
            picture: None,
            scale: window.scale_factor(),
            drawn: (0, 0),
            lines: Lines::Quads,
            strip: strip(window.scale_factor()),
            _subscriptions: [wanted, activation],
        }
    }

    /// Starts or drops the timer.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let moves = self.active && self.drive != Drive::Fixed;
        self.clock.run(moves);
        COUNTS.set_offset(drift(self.clock.now()));
        let (fps, snapped) = match self.drive {
            _ if !moves => (0., false),
            Drive::Fixed => (0., false),
            Drive::Timer(fps) => (fps, false),
            Drive::Snapped(fps) => (fps, true),
            Drive::Screen => {
                self.timer = None;
                cx.notify();
                return;
            }
        };
        if fps == 0. {
            self.timer = None;
            return;
        }
        let step = Duration::from_secs_f32(1. / fps);
        self.timer = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(step).await;
                let alive = this.update(cx, |this, cx| {
                    COUNTS.ticks.fetch_add(1, Relaxed);
                    if !snapped || this.pixels() != this.drawn {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    /// Offset now, in device pixels.
    fn pixels(&self) -> (i32, i32) {
        let (x, y) = drift(self.clock.now());
        (
            (x * self.scale).floor() as i32,
            (y * self.scale).floor() as i32,
        )
    }
}

impl Render for Neon {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        COUNTS.backdrops.fetch_add(1, Relaxed);
        self.scale = window.scale_factor();
        self.drawn = self.pixels();
        if self.active && self.drive == Drive::Screen {
            window.request_animation_frame();
        }
        let offset = (
            self.drawn.0 as f32 / self.scale,
            self.drawn.1 as f32 / self.scale,
        );
        let (blob, picture) = (Arc::clone(&self.blob), self.picture.clone());
        let (lines, strip, scale) = (self.lines, Arc::clone(&self.strip), self.scale);
        div()
            .size_full()
            .overflow_hidden()
            .bg(Rgba {
                r: 14. / 255.,
                g: 15. / 255.,
                b: 19. / 255.,
                a: 1.,
            })
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let all = |window: &mut Window| {
                            paint(bounds, offset, blob.clone(), picture.clone(), window);
                            match lines {
                                Lines::None => {}
                                Lines::Quads | Lines::Layer => quads(bounds, window),
                                Lines::Strip => stretch(bounds, &strip, scale, window),
                            }
                        };
                        match lines {
                            Lines::None | Lines::Quads => all(window),
                            Lines::Layer | Lines::Strip => window.paint_layer(bounds, all),
                        }
                    },
                )
                .size_full(),
            )
    }
}

fn paint(
    bounds: Bounds<Pixels>,
    offset: (f32, f32),
    blob: Arc<RenderImage>,
    picture: Option<Arc<RenderImage>>,
    window: &mut Window,
) {
    if let Some(picture) = picture {
        cover(bounds, picture, window);
    }
    let texels = blob.size(0);
    let (width, height) = (
        i32::from(texels.width) as f32 * TEXEL,
        i32::from(texels.height) as f32 * TEXEL,
    );
    let left = f32::from(bounds.size.width) - RIGHT - BLOB.0 - MARGIN + offset.0;
    let origin = bounds.origin + point(px(left), px(TOP - MARGIN + offset.1));
    let target = Bounds::new(origin, size(px(width), px(height)));
    // Half a texel in: the atlas has no margin.
    let mask = Bounds::new(
        origin + point(px(TEXEL / 2.), px(TEXEL / 2.)),
        size(px(width - TEXEL), px(height - TEXEL)),
    );
    window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
        let _ = window.paint_image(target, Corners::default(), blob, 0, false);
    });
}

/// One quad per line: no tile, a quarter of the pixels.
fn quads(bounds: Bounds<Pixels>, window: &mut Window) {
    let line = Rgba {
        r: 1.,
        g: 1.,
        b: 1.,
        a: 0.02,
    };
    let mut y = 0.;
    while y < f32::from(bounds.size.height) {
        let origin = bounds.origin + point(px(0.), px(y));
        window.paint_quad(fill(
            Bounds::new(origin, size(bounds.size.width, px(1.))),
            line,
        ));
        y += LINE_STEP;
    }
}

/// Height of the strip, in device pixels.
const STRIP: u32 = 1024;

/// The lines as a picture 4 pixels wide, drawn pixel for pixel in height.
fn strip(scale: f32) -> Arc<RenderImage> {
    let image = RgbaImage::from_fn(4, STRIP, |_, y| {
        let on = (y as f32 / scale) % LINE_STEP < 1.;
        image::Rgba([255, 255, 255, if on { 5 } else { 0 }])
    });
    Arc::new(RenderImage::new([Frame::new(image)]))
}

/// The strip across the window: only its middle texels are in sight, the
/// atlas has no margin.
fn stretch(bounds: Bounds<Pixels>, strip: &Arc<RenderImage>, scale: f32, window: &mut Window) {
    let width = f32::from(bounds.size.width);
    let height = STRIP as f32 / scale;
    let mut y = 0.;
    while y < f32::from(bounds.size.height) {
        let origin = bounds.origin + point(px(-width / 2.), px(y));
        let target = Bounds::new(origin, size(px(width * 2.), px(height)));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            let _ = window.paint_image(target, Corners::default(), Arc::clone(strip), 0, false);
        });
        y += height;
    }
}

/// The picture over the whole window, not distorted, under its veil.
fn cover(bounds: Bounds<Pixels>, picture: Arc<RenderImage>, window: &mut Window) {
    let of = picture.size(0);
    let (w, h) = (i32::from(of.width) as f32, i32::from(of.height) as f32);
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let ratio = (width / w).max(height / h);
    let (dw, dh) = (w * ratio, h * ratio);
    let origin = bounds.origin + point(px((width - dw) / 2.), px((height - dh) / 2.));
    let target = Bounds::new(origin, size(px(dw), px(dh)));
    let _ = window.paint_image(target, Corners::default(), picture, 0, false);
    let veil = Rgba {
        r: 14. / 255.,
        g: 15. / 255.,
        b: 19. / 255.,
        a: 0.6,
    };
    window.paint_quad(fill(bounds, veil));
}

/// Alpha of the gradient, blurred; the colour is the same everywhere.
fn blob() -> Arc<RenderImage> {
    let width = ((BLOB.0 + 2. * MARGIN) / TEXEL).ceil() as usize;
    let height = ((BLOB.1 + 2. * MARGIN) / TEXEL).ceil() as usize;
    let (rx, ry) = (BLOB.0 / 2., BLOB.1 / 2.);
    let mut alpha = vec![0f32; width * height];
    for (index, alpha) in alpha.iter_mut().enumerate() {
        let x = (index % width) as f32 * TEXEL + TEXEL / 2. - MARGIN - rx;
        let y = (index / width) as f32 * TEXEL + TEXEL / 2. - MARGIN - ry;
        let away = ((x / rx).powi(2) + (y / ry).powi(2)).sqrt();
        *alpha = ALPHA * (1. - away).max(0.);
    }
    let alpha = blur(
        &blur(&alpha, width, height, 1, width),
        width,
        height,
        width,
        1,
    );
    let mut pixels = Vec::with_capacity(alpha.len() * 4);
    for a in alpha {
        pixels.extend([COLOR[2], COLOR[1], COLOR[0], (a * 255.).round() as u8]);
    }
    let image = RgbaImage::from_raw(width as u32, height as u32, pixels).unwrap_or_default();
    Arc::new(RenderImage::new([Frame::new(image)]))
}

/// Gaussian blur along one axis (`step` between texels, `line` unused axis).
fn blur(from: &[f32], width: usize, height: usize, step: usize, _line: usize) -> Vec<f32> {
    let sigma = SIGMA / TEXEL;
    let reach = (3. * sigma).ceil() as isize;
    let weights: Vec<f32> = (-reach..=reach)
        .map(|k| (-(k as f32).powi(2) / (2. * sigma * sigma)).exp())
        .collect();
    let total: f32 = weights.iter().sum();
    let (len, horizontal) = if step == 1 {
        (width, true)
    } else {
        (height, false)
    };
    (0..from.len())
        .map(|index| {
            let place = if horizontal {
                index % width
            } else {
                index / width
            } as isize;
            let sum: f32 = (-reach..=reach)
                .zip(&weights)
                .filter(|(k, _)| (0..len as isize).contains(&(place + k)))
                .map(|(k, w)| w * from[(index as isize + k * step as isize) as usize])
                .sum();
            sum / total
        })
        .collect()
}
