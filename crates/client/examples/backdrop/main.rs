//! Prototype jetable du fond de la V1.4 (T43) : taches de dégradé et grain.
//!
//! ```text
//! cargo run --release -p disvoice-client --example backdrop -- \
//!     --track a --theme light --size 1440x900 --measure
//! ```
//!
//! Pistes : (a) image entière calculée hors du fil de l'interface ;
//! (b) taches en basse résolution étirées par GPUI et tuile de grain répétée ;
//! (c) dégradés linéaires de GPUI, sans grain ; (d) ombres floues de GPUI
//! (`box_shadow`), sans grain, essai en plus.

mod measure;
mod pixels;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use clap::Parser;
use gpui::{
    App, AppContext as _, Application, Bounds, BoxShadow, Context, Corners, FontWeight,
    IntoElement, ParentElement as _, Render, RenderImage, Styled as _, Subscription, Task, Window,
    WindowBounds, WindowOptions, canvas, div, linear_color_stop, linear_gradient, point, px,
    relative, rgb, rgba, size,
};
use image::{Frame, RgbaImage};

use pixels::{BLOBS, Mode};

/// Piste essayée.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Track {
    A,
    B,
    C,
    D,
}

#[derive(Parser, Clone, Debug)]
struct Args {
    /// Piste : a, b, c ou d.
    #[arg(long, value_enum, default_value = "a")]
    track: Track,
    /// Thème : light ou dark.
    #[arg(long, value_enum, default_value = "light")]
    theme: Mode,
    /// Taille logique de la fenêtre, LARGEURxHAUTEUR.
    #[arg(long, default_value = "1440x900")]
    size: String,
    /// Mesure puis quitte.
    #[arg(long)]
    measure: bool,
    /// Capture de la fenêtre (PNG) une fois le fond affiché.
    #[arg(long)]
    shot: Option<PathBuf>,
    /// Points logiques par texel des taches.
    #[arg(long, default_value_t = 8.0)]
    step: f32,
    /// Côté de la tuile de grain, en pixels de l'écran.
    #[arg(long, default_value_t = 256)]
    tile: usize,
}

impl Args {
    fn logical_size(&self) -> (f32, f32) {
        let mut parts = self
            .size
            .split('x')
            .map(|p| p.parse::<f32>().unwrap_or(0.0));
        let w = parts.next().unwrap_or(1440.0).max(200.0);
        let h = parts.next().unwrap_or(900.0).max(200.0);
        (w, h)
    }
}

/// Compteurs d'images : passages dans `render` et dans `paint`.
#[derive(Default)]
pub struct Probe {
    pub renders: Cell<u64>,
    pub paints: Cell<u64>,
    pub recording: Cell<bool>,
    pub stamps: RefCell<Vec<Instant>>,
}

/// Résultat d'un calcul, envoyé du fil de calcul vers l'interface.
pub enum Computed {
    Whole(RgbaImage),
    Pieces {
        blobs: Vec<PieceData>,
        grain: RgbaImage,
    },
}

pub struct PieceData {
    blob: usize,
    offset: [f32; 2],
    size: [f32; 2],
    image: RgbaImage,
}

/// Paramètres d'un calcul.
#[derive(Clone, Copy)]
pub struct Job {
    pub track: Track,
    pub mode: Mode,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub step: f32,
    pub tile: usize,
    pub threads: usize,
}

impl Job {
    /// Calcule le fond ; rien pour les pistes C et D.
    pub fn run(self) -> Option<Computed> {
        match self.track {
            Track::A => {
                let layers: Vec<_> = BLOBS
                    .iter()
                    .map(|b| (*b, pixels::blob_layer(b, self.mode, self.step)))
                    .collect();
                let tile = pixels::grain_tile(self.tile, self.scale);
                Some(Computed::Whole(pixels::whole_image(
                    self.width,
                    self.height,
                    self.scale,
                    self.mode,
                    &layers,
                    &tile,
                    self.threads,
                )))
            }
            Track::B => {
                let blobs = BLOBS
                    .iter()
                    .enumerate()
                    .map(|(i, b)| {
                        let layer = pixels::blob_layer(b, self.mode, self.step);
                        PieceData {
                            blob: i,
                            offset: layer.offset,
                            size: [
                                layer.width as f32 * layer.step,
                                layer.height as f32 * layer.step,
                            ],
                            image: layer.to_bgra(),
                        }
                    })
                    .collect();
                let grain = pixels::grain_tile(self.tile, self.scale).to_overlay(self.mode);
                Some(Computed::Pieces { blobs, grain })
            }
            Track::C | Track::D => None,
        }
    }
}

fn render_image(image: RgbaImage) -> Arc<RenderImage> {
    Arc::new(RenderImage::new([Frame::new(image)]))
}

struct Piece {
    blob: usize,
    offset: [f32; 2],
    size: [f32; 2],
    image: Arc<RenderImage>,
}

/// Ce que le fond affiche.
enum Bg {
    Hidden,
    Whole(Arc<RenderImage>),
    Pieces {
        blobs: Vec<Piece>,
        grain: Arc<RenderImage>,
        tile_points: f32,
    },
    Linear,
    Shadows,
}

pub struct Backdrop {
    args: Args,
    probe: Rc<Probe>,
    bg: Bg,
    /// Génération du dernier redimensionnement (piste A).
    generation: u64,
    recompute: Option<Task<()>>,
    pub recomputes: u32,
    /// Images de fond installées (calculs aboutis).
    pub installs: u32,
    _measure: Option<Task<()>>,
    _bounds: Subscription,
}

impl Backdrop {
    fn new(args: Args, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bounds =
            cx.observe_window_bounds(window, |this, window, cx| this.bounds_changed(window, cx));
        let mut this = Self {
            args: args.clone(),
            probe: Rc::new(Probe::default()),
            bg: Bg::Hidden,
            generation: 0,
            recompute: None,
            recomputes: 0,
            installs: 0,
            _measure: None,
            _bounds: bounds,
        };
        if args.measure {
            this._measure = Some(measure::start(window, cx));
        } else {
            this.show(window, cx);
        }
        this
    }

    pub fn probe(&self) -> Rc<Probe> {
        self.probe.clone()
    }

    pub fn args_track(&self) -> Track {
        self.args.track
    }

    pub fn job(&self, window: &Window) -> Job {
        let viewport = window.viewport_size();
        Job {
            track: self.args.track,
            mode: self.args.theme,
            width: viewport.width.into(),
            height: viewport.height.into(),
            scale: window.scale_factor(),
            step: self.args.step,
            tile: self.args.tile,
            threads: measure::threads(),
        }
    }

    pub fn shot_path(&self) -> Option<PathBuf> {
        self.args.shot.clone()
    }

    pub fn requested(&self) -> (f32, f32) {
        self.args.logical_size()
    }

    /// Calcule le fond hors du fil de l'interface puis l'affiche.
    pub fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.args.track {
            Track::C => self.bg = Bg::Linear,
            Track::D => self.bg = Bg::Shadows,
            Track::A | Track::B => {
                let job = self.job(window);
                self.spawn_compute(job, None, window, cx);
            }
        }
        cx.notify();
    }

    fn spawn_compute(
        &mut self,
        job: Job,
        delay: Option<Duration>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let generation = self.generation;
        self.recompute = Some(cx.spawn_in(window, async move |this, cx| {
            if let Some(delay) = delay {
                cx.background_executor().timer(delay).await;
            }
            let computed = cx
                .background_executor()
                .spawn(async move { job.run() })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.generation == generation
                    && let Some(computed) = computed
                {
                    this.install(computed, job.scale, window);
                    cx.notify();
                }
            });
        }));
    }

    fn install(&mut self, computed: Computed, scale: f32, window: &mut Window) {
        self.installs += 1;
        let old = std::mem::replace(&mut self.bg, Bg::Hidden);
        self.bg = match computed {
            Computed::Whole(image) => Bg::Whole(render_image(image)),
            Computed::Pieces { blobs, grain } => Bg::Pieces {
                blobs: blobs
                    .into_iter()
                    .map(|p| Piece {
                        blob: p.blob,
                        offset: p.offset,
                        size: p.size,
                        image: render_image(p.image),
                    })
                    .collect(),
                grain: render_image(grain),
                tile_points: self.args.tile as f32 / scale,
            },
        };
        // L'ancienne image quitte l'atlas de GPUI, sinon elle y reste.
        match old {
            Bg::Whole(image) => {
                let _ = window.drop_image(image);
            }
            Bg::Pieces { blobs, grain, .. } => {
                for p in blobs {
                    let _ = window.drop_image(p.image);
                }
                let _ = window.drop_image(grain);
            }
            Bg::Hidden | Bg::Linear | Bg::Shadows => {}
        }
    }

    /// Piste A : pendant le geste, l'ancienne image est étirée ; on
    /// recalcule 150 ms après le dernier changement de taille.
    fn bounds_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.args.track != Track::A || matches!(self.bg, Bg::Hidden) {
            return;
        }
        self.generation += 1;
        self.recomputes += 1;
        let job = self.job(window);
        self.spawn_compute(job, Some(Duration::from_millis(150)), window, cx);
    }
}

impl Render for Backdrop {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.probe.renders.set(self.probe.renders.get() + 1);
        let mode = self.args.theme;
        let [r, g, b] = mode.base();
        let base = ((r * 255.0) as u32) << 16 | ((g * 255.0) as u32) << 8 | (b * 255.0) as u32;
        let mut root = div().size_full().relative().overflow_hidden().bg(rgb(base));
        root = match &self.bg {
            Bg::Hidden => root,
            Bg::Whole(image) => root.child(whole_canvas(image.clone())),
            Bg::Pieces {
                blobs,
                grain,
                tile_points,
            } => root.child(pieces_canvas(blobs, grain.clone(), *tile_points)),
            Bg::Linear => root.children(linear_layers(mode)),
            Bg::Shadows => root.child(shadow_layers(mode)),
        };
        let probe = self.probe.clone();
        root.child(content(mode)).child(
            canvas(
                |_, _, _| {},
                move |_, _, _, _| {
                    probe.paints.set(probe.paints.get() + 1);
                    if probe.recording.get() {
                        probe.stamps.borrow_mut().push(Instant::now());
                    }
                },
            )
            .absolute()
            .size(px(1.)),
        )
    }
}

/// Piste A : l'image entière, étirée à la taille actuelle de la fenêtre.
fn whole_canvas(image: Arc<RenderImage>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let _ = window.paint_image(bounds, Corners::default(), image, 0, false);
        },
    )
    .absolute()
    .size_full()
}

/// Piste B : chaque tache accrochée à son coin, puis la tuile de grain.
fn pieces_canvas(blobs: &[Piece], grain: Arc<RenderImage>, tile_points: f32) -> impl IntoElement {
    let blobs: Vec<_> = blobs
        .iter()
        .map(|p| (p.blob, p.offset, p.size, p.image.clone()))
        .collect();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            for (blob, offset, sz, image) in blobs {
                let r = BLOBS[blob].rect(w, h);
                let b = Bounds::new(
                    point(px(r[0] + offset[0]), px(r[1] + offset[1])),
                    size(px(sz[0]), px(sz[1])),
                );
                let _ = window.paint_image(b, Corners::default(), image, 0, false);
            }
            let cols = (w / tile_points).ceil() as usize;
            let rows = (h / tile_points).ceil() as usize;
            for j in 0..rows {
                for i in 0..cols {
                    let b = Bounds::new(
                        point(px(i as f32 * tile_points), px(j as f32 * tile_points)),
                        size(px(tile_points), px(tile_points)),
                    );
                    let _ = window.paint_image(b, Corners::default(), grain.clone(), 0, false);
                }
            }
        },
    )
    .absolute()
    .size_full()
}

/// Piste C : deux dégradés linéaires en diagonale.
fn linear_layers(mode: Mode) -> Vec<gpui::Div> {
    let k = mode.blob_opacity();
    let alpha = |a: f32| (a * k * 255.0) as u32;
    vec![
        div().absolute().size_full().bg(linear_gradient(
            225.,
            linear_color_stop(rgba(0xF0806000 | alpha(0.6)), 0.),
            linear_color_stop(rgba(0xF6A88C00), 0.5),
        )),
        div().absolute().size_full().bg(linear_gradient(
            45.,
            linear_color_stop(rgba(0x96A5E600 | alpha(0.5)), 0.),
            linear_color_stop(rgba(0xBEC8F000), 0.5),
        )),
    ]
}

/// Piste D : chaque tache est l'ombre floue d'une ellipse transparente.
fn shadow_layers(mode: Mode) -> gpui::Div {
    let k = mode.blob_opacity();
    let colors = [(0xF08060u32, 0xF6A88Cu32), (0x96A5E6u32, 0xBEC8F0u32)];
    // Rectangles pour une fenêtre de référence : le recalage au coin se fait
    // en pourcentage via `right`/`bottom`.
    let mut layer = div().absolute().size_full();
    for (i, blob) in BLOBS.iter().enumerate() {
        let r = blob.rect(0.0, 0.0);
        let (w, h) = (r[2], r[3]);
        let (inner, outer) = colors[i];
        let a = |v: f32| (v * k * 255.0) as u32;
        let mut el = div()
            .absolute()
            .w(px(w))
            .h(px(h))
            .rounded(px(h.min(w) / 2.))
            .shadow(vec![
                BoxShadow {
                    color: rgba(outer << 8 | a(0.40)).into(),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(110.),
                    spread_radius: px(-h * 0.12),
                },
                BoxShadow {
                    color: rgba(inner << 8 | a(0.55)).into(),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(120.),
                    spread_radius: px(-h * 0.30),
                },
            ]);
        // r = [x, y, w, h] pour une fenêtre 0×0 : x = right − w ou left,
        // y = top ou bottom − h.
        el = if i == 0 {
            el.top(px(r[1])).right(px(-(r[0] + w)))
        } else {
            el.left(px(r[0])).bottom(px(-(r[1] + h)))
        };
        layer = layer.child(el);
    }
    layer
}

/// Titre en deux tons et panneau translucide.
fn content(mode: Mode) -> impl IntoElement {
    let (text, muted, panel, border, shadow) = match mode {
        Mode::Light => (
            0x15161Au32,
            0x5A5F73u32,
            0xFFFFFFB8u32,
            0x15161A12u32,
            0x3C325A40u32,
        ),
        Mode::Dark => (0xF2F1EE, 0xA3A7B8, 0x20212AB8, 0xFFFFFF12, 0x00000040),
    };
    div()
        .absolute()
        .size_full()
        .p(px(48.))
        .flex()
        .flex_col()
        .gap(px(40.))
        .text_color(rgb(text))
        .child(
            div()
                .text_size(px(68.))
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(relative(1.02))
                .child("Bon retour, Camille.")
                .child(
                    div()
                        .text_color(rgb(muted))
                        .child("Voici ce qui vous attend."),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(24.))
                .child(card(panel, border, shadow, muted, "Non-lus", "128"))
                .child(card(panel, border, shadow, muted, "Mentions", "7"))
                .child(card(panel, border, shadow, muted, "En vocal", "12")),
        )
}

fn card(
    panel: u32,
    border: u32,
    shadow: u32,
    muted: u32,
    label: &'static str,
    value: &'static str,
) -> impl IntoElement {
    div()
        .w(px(300.))
        .h(px(180.))
        .p(px(24.))
        .rounded(px(24.))
        .bg(rgba(panel))
        .border_1()
        .border_color(rgba(border))
        .shadow(vec![BoxShadow {
            color: rgba(shadow).into(),
            offset: point(px(0.), px(20.)),
            blur_radius: px(50.),
            spread_radius: px(-24.),
        }])
        .flex()
        .flex_col()
        .justify_between()
        .child(div().text_size(px(15.)).text_color(rgb(muted)).child(label))
        .child(
            div()
                .text_size(px(56.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(value),
        )
}

fn main() {
    let args = Args::parse();
    let (w, h) = args.logical_size();
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..WindowOptions::default()
        };
        let args = args.clone();
        if let Err(error) = cx.open_window(options, |window, cx| {
            cx.new(|cx| Backdrop::new(args, window, cx))
        }) {
            println!("fenêtre impossible à ouvrir : {error}");
            cx.quit();
        }
        cx.activate(true);
    });
}
