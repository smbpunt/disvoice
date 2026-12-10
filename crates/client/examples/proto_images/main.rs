//! Throwaway prototype of V1.6 (T75): what images cost in memory in
//! GPUI 0.2.2, and whether that memory is given back.
//!
//! ```text
//! cargo run --release -p disvoice-client --example proto_images -- --case gen
//! cargo run --release -p disvoice-client --example proto_images -- --case a --cache gpui
//! ```
//!
//! (a) thread of 200 thumbnails scrolled end to end by code, then left;
//! (b) viewer on a 2560 px image opened and closed 20 times;
//! (c) 10 animated GIFs visible at once, then scrolled out of view.
//! No system event is ever sent: scrolling is `ListState::scroll_by`, the
//! window is a non-activating panel that never takes the keyboard, and it
//! closes itself when the measure ends.

mod alloc;
mod assets;
mod cache;
mod gifplay;
mod macos;
mod mem;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

use clap::Parser;
use gpui::{
    AnyElement, App, AppContext as _, Application, AsyncWindowContext, Bounds, Context, Entity,
    InteractiveElement as _, IntoElement, ListAlignment, ListOffset, ListState, ObjectFit,
    ParentElement as _, Pixels, Render, Styled as _, StyledImage as _, Task, WeakEntity, Window,
    WindowBounds, WindowOptions, canvas, div, image_cache, img, list, px, rgb, rgba, size,
};

use cache::{GpuiProbe, OwnCache, Served};
use gifplay::GifPlayer;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
enum Case {
    Gen,
    Decode,
    A,
    B,
    C,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
enum CacheKind {
    /// `img()` without a cache: GPUI's global asset store.
    None,
    /// GPUI's `RetainAllImageCache` attached to the view (main track).
    Gpui,
    /// Our cache: visible images and their neighbours only (fallback 1).
    Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
enum GifMode {
    /// Fully decoded and animated by `img()` (main track).
    Animated,
    /// Still thumbnail of the first frame (fallback 3).
    Frozen,
    /// Still thumbnails, one of them animated (fallback 3, "hover").
    Hover,
    /// Animated, decoded one frame at a time (option outside the list).
    Stream,
    /// Still thumbnails, one of them streamed (fallback 3 + streaming).
    HoverStream,
}

#[derive(Parser, Clone, Debug)]
struct Args {
    #[arg(long, value_enum)]
    case: Case,
    #[arg(long, value_enum, default_value = "gpui")]
    cache: CacheKind,
    /// Longest side of the thumbnails (400, 320, 240).
    #[arg(long, default_value_t = 400)]
    side: u32,
    /// mixed (JPEG and PNG alternating), jpeg, png, webp.
    #[arg(long, default_value = "mixed")]
    format: String,
    #[arg(long, value_enum, default_value = "animated")]
    gif: GifMode,
    /// Pixels scrolled per frame.
    #[arg(long, default_value_t = 60.0)]
    step: f32,
    /// Screenshot of our own window at the end of the scroll (PNG).
    #[arg(long)]
    shot: Option<PathBuf>,
    #[arg(long)]
    display: Option<usize>,
    /// Print `footprint <pid>` (categories) at the start and at the peak.
    #[arg(long)]
    detail: bool,
    /// Control run: grey boxes of the same size instead of the images.
    #[arg(long)]
    no_images: bool,
    /// Attach the cache with the `image_cache` element around the list
    /// (`element`) or on each `img` (`img`).
    #[arg(long, default_value = "img")]
    attach: String,
    /// Call `malloc_zone_pressure_relief` after evictions and on leaving.
    #[arg(long)]
    relief: bool,
    /// Wait before the starting figure, in ms.
    #[arg(long, default_value_t = 3000)]
    settle_ms: u64,
}

#[derive(Default)]
struct Probe {
    /// Time the app was seen active (sampled at each draw), and how many
    /// times it was deactivated by us.
    active_ms: Cell<f64>,
    deactivations: Cell<u64>,
    last_draw: Cell<Option<Instant>>,
    paints: Cell<u64>,
    stamps: RefCell<Vec<Instant>>,
}

#[derive(Clone)]
enum CacheHandle {
    None,
    Gpui(Entity<GpuiProbe>),
    Own(Entity<OwnCache>),
}

impl CacheHandle {
    fn new(kind: CacheKind, served: Rc<Served>, relief: bool, cx: &mut App) -> Self {
        match kind {
            CacheKind::None => Self::None,
            CacheKind::Gpui => Self::Gpui(GpuiProbe::new(served, cx)),
            CacheKind::Own => Self::Own(OwnCache::new(served, relief, cx)),
        }
    }

    fn wrap(&self, child: impl IntoElement) -> AnyElement {
        match self {
            Self::None => div().size_full().child(child).into_any_element(),
            Self::Gpui(e) => image_cache(e.clone())
                .size_full()
                .child(child)
                .into_any_element(),
            Self::Own(e) => image_cache(e.clone())
                .size_full()
                .child(child)
                .into_any_element(),
        }
    }

    fn attach(&self, image: gpui::Img) -> gpui::Img {
        match self {
            Self::None => image,
            Self::Gpui(e) => image.image_cache(e),
            Self::Own(e) => image.image_cache(e),
        }
    }

    fn len(&self, cx: &App) -> Option<usize> {
        match self {
            Self::None => None,
            Self::Gpui(e) => Some(e.read(cx).inner.read(cx).len()),
            Self::Own(e) => {
                let c = e.read(cx);
                println!(
                    "cache_propre max_entrees={} evictions={}",
                    c.max_entries, c.evictions
                );
                Some(c.len())
            }
        }
    }
}

enum Row {
    Thumb { path: PathBuf, w: f32, h: f32 },
    Text,
    Gifs,
}

type Placed = Rc<RefCell<HashMap<usize, (u64, Bounds<Pixels>)>>>;

struct Thread {
    list: ListState,
    rows: Rc<Vec<Row>>,
    cache: CacheHandle,
    served: Rc<Served>,
    placed: Placed,
    viewport: Rc<Cell<Bounds<Pixels>>>,
    gif: GifMode,
    players: Rc<Vec<Entity<GifPlayer>>>,
    per_img: bool,
}

impl Thread {
    fn new(
        rows: Vec<Row>,
        kind: CacheKind,
        gif: GifMode,
        players: Vec<Entity<GifPlayer>>,
        relief: bool,
        per_img: bool,
        cx: &mut App,
    ) -> Self {
        let served = Rc::new(Served::default());
        Self {
            // Overdraw of one screen: the neighbours are laid out (and
            // their images requested) before they come into view.
            list: ListState::new(rows.len(), ListAlignment::Top, px(900.)),
            rows: Rc::new(rows),
            cache: CacheHandle::new(kind, served.clone(), relief, cx),
            served,
            placed: Rc::default(),
            viewport: Rc::default(),
            gif,
            players: Rc::new(players),
            per_img,
        }
    }
}

const GIF_SHOWN_W: f32 = 272.0;
const GIF_SHOWN_H: f32 = 204.0;

fn row(
    ix: usize,
    kind: &Row,
    frame: u64,
    placed: &Placed,
    gif: GifMode,
    players: &[Entity<GifPlayer>],
    cache: Option<&CacheHandle>,
) -> AnyElement {
    let at = |i: gpui::Img| match cache {
        Some(c) => c.attach(i),
        None => i,
    };
    let body = match kind {
        Row::Thumb { w, h, .. } if gif == GifMode::Hover => div()
            .w(px(*w))
            .h(px(*h))
            .bg(rgb(0xB0B4C0))
            .into_any_element(),
        Row::Thumb { path, w, h } => at(img(path.clone())).w(px(*w)).h(px(*h)).into_any_element(),
        Row::Text => div().h(px(4.)).into_any_element(),
        Row::Gifs => div()
            .flex()
            .flex_wrap()
            .gap_2()
            .children((0..assets::GIF_COUNT).map(|k| {
                let animated = || {
                    at(img(assets::gif_path(k)))
                        .id(("gif", k))
                        .w(px(GIF_SHOWN_W))
                        .h(px(GIF_SHOWN_H))
                        .into_any_element()
                };
                let still = || {
                    at(img(assets::gif_still_shown(k)))
                        .w(px(GIF_SHOWN_W))
                        .h(px(GIF_SHOWN_H))
                        .into_any_element()
                };
                match gif {
                    GifMode::Animated => animated(),
                    GifMode::Frozen => still(),
                    GifMode::Hover if k == 0 => animated(),
                    GifMode::Hover => still(),
                    GifMode::Stream => players[k].clone().into_any_element(),
                    GifMode::HoverStream if k == 0 => players[0].clone().into_any_element(),
                    GifMode::HoverStream => still(),
                }
            }))
            .into_any_element(),
    };
    let placed = placed.clone();
    div()
        .relative()
        .flex()
        .flex_col()
        .gap_1()
        .px_4()
        .py_2()
        .child(format!("Message {ix} : texte du message"))
        .child(body)
        .child(
            canvas(
                move |bounds, _, _| {
                    placed.borrow_mut().insert(ix, (frame, bounds));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .into_any_element()
}

impl Render for Thread {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = self.served.frame.get() + 1;
        self.served.frame.set(frame);
        let own = match &self.cache {
            CacheHandle::Own(e) => {
                e.update(cx, |c, cx| c.sweep(window, cx));
                Some(e.clone())
            }
            _ => None,
        };
        let rows = self.rows.clone();
        let placed = self.placed.clone();
        let gif = self.gif;
        let players = self.players.clone();
        let per_img = self.per_img;
        let cache = self.cache.clone();
        let thread = list(self.list.clone(), move |ix, _, _| {
            let c = per_img.then_some(&cache);
            row(ix, &rows[ix], frame, &placed, gif, &players, c)
        })
        .size_full();
        let viewport = self.viewport.clone();
        div()
            .relative()
            .size_full()
            .child(if self.per_img {
                div().size_full().child(thread).into_any_element()
            } else {
                self.cache.wrap(thread)
            })
            .child(
                canvas(
                    move |b, _, _| viewport.set(b),
                    move |_, _, window, cx| {
                        if let Some(own) = &own {
                            cache::request_sweep_frame(own, frame, window, cx);
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
    }
}

struct Viewer {
    cache: CacheHandle,
    served: Rc<Served>,
}

impl Render for Viewer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.served.frame.set(self.served.frame.get() + 1);
        div().size_full().bg(rgba(0x000000cc)).p(px(24.)).child(
            self.cache.wrap(
                img(assets::big_path())
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            ),
        )
    }
}

enum Content {
    Empty,
    Thread(Entity<Thread>),
    Viewer(Entity<Viewer>),
}

struct Proto {
    content: Content,
    probe: Rc<Probe>,
    _task: Option<Task<()>>,
}

impl Render for Proto {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let probe = self.probe.clone();
        guard(&probe);
        let content = match &self.content {
            Content::Empty => div().into_any_element(),
            Content::Thread(t) => t.clone().into_any_element(),
            Content::Viewer(v) => v.clone().into_any_element(),
        };
        div()
            .relative()
            .size_full()
            .bg(rgb(0xF4F2EE))
            .text_color(rgb(0x15161A))
            .text_size(px(14.))
            .child(content)
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, _, _| {
                        probe.paints.set(probe.paints.get() + 1);
                        probe.stamps.borrow_mut().push(Instant::now());
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
    }
}

/// On every draw (main thread): if the app is active, count the time
/// since the previous draw as "active" and hand activation back.
fn guard(probe: &Probe) {
    let now = Instant::now();
    let (active, _) = macos::status();
    if active {
        if let Some(last) = probe.last_draw.get() {
            probe
                .active_ms
                .set(probe.active_ms.get() + (now - last).as_secs_f64() * 1000.0);
        }
        macos::deactivate();
        probe.deactivations.set(probe.deactivations.get() + 1);
    }
    probe.last_draw.set(Some(now));
}

async fn sleep(cx: &AsyncWindowContext, ms: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(ms))
        .await;
}

async fn frames(probe: &Rc<Probe>, cx: &AsyncWindowContext, n: u64) {
    let target = probe.paints.get() + n;
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(500) {
        if probe.paints.get() >= target {
            return;
        }
        sleep(cx, 1).await;
    }
}

fn pct(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    v[((p / 100.0) * (v.len() - 1) as f64).round() as usize]
}

fn intervals(probe: &Rc<Probe>, from: usize) -> String {
    let stamps = probe.stamps.borrow();
    let s = &stamps[from.min(stamps.len())..];
    let gaps: Vec<f64> = s
        .windows(2)
        .map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0)
        .collect();
    format!(
        "n={} p50={:.2} p95={:.2} max={:.2} (ms)",
        gaps.len(),
        pct(&gaps, 50.0),
        pct(&gaps, 95.0),
        pct(&gaps, 100.0)
    )
}

fn p95(probe: &Rc<Probe>, from: usize) -> f64 {
    let stamps = probe.stamps.borrow();
    let s = &stamps[from.min(stamps.len())..];
    let gaps: Vec<f64> = s
        .windows(2)
        .map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0)
        .collect();
    pct(&gaps, 95.0)
}

fn verdict(ok: bool) -> &'static str {
    if ok { "OK" } else { "ECHEC" }
}

/// Screenshot of our own window only (`screencapture -l <id>`), the id
/// read by `winid.swift` from our own pid. No click, no focus change.
fn shot(path: &std::path::Path) {
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/examples/proto_images/winid.swift"
    );
    let out = Command::new("swift")
        .arg(script)
        .arg(std::process::id().to_string())
        .output();
    let id = out.ok().and_then(|o| {
        String::from_utf8_lossy(&o.stdout)
            .split_whitespace()
            .next()
            .map(str::to_string)
    });
    match id {
        Some(id) => {
            let status = Command::new("screencapture")
                .args(["-x", "-o", "-l", &id])
                .arg(path)
                .status();
            println!("capture fenetre={id} {} : {status:?}", path.display());
        }
        None => println!("capture impossible : numero de fenetre introuvable"),
    }
}

struct Run {
    args: Args,
    probe: Rc<Probe>,
    peak: mem::Peak,
    t0: Instant,
}

impl Run {
    fn detail(&self) {
        if !self.args.detail {
            return;
        }
        if let Ok(o) = Command::new("footprint")
            .arg(std::process::id().to_string())
            .output()
        {
            for line in String::from_utf8_lossy(&o.stdout).lines().take(16) {
                println!("  footprint| {line}");
            }
        }
        if std::env::var("T75_HEAP").is_ok()
            && let Ok(o) = Command::new("heap")
                .args([&std::process::id().to_string(), "-sortBySize"])
                .output()
        {
            for line in String::from_utf8_lossy(&o.stdout).lines().take(45) {
                println!("  heap| {line}");
            }
        }
    }

    fn log(&self, label: &str) -> u64 {
        mem::log(self.t0, label)
    }

    async fn settle(&self, cx: &AsyncWindowContext) -> u64 {
        frames(&self.probe, cx, 3).await;
        sleep(cx, self.args.settle_ms).await;
        if self.args.relief {
            mem::relief();
        }
        let m0 = self.log("depart (fenetre vide)");
        self.detail();
        self.peak.reset();
        m0
    }

    async fn active(&self, this: &WeakEntity<Proto>, cx: &mut AsyncWindowContext, label: &str) {
        let active = this
            .update_in(cx, |_, window, _| window.is_window_active())
            .unwrap_or(false);
        let (app_active, key_window) = macos::status();
        println!(
            "fenetre_active={active} app_active={app_active} fenetre_cle={key_window} app_au_premier_plan={} ({label})",
            macos::front_app()
        );
    }

    fn set(&self, this: &WeakEntity<Proto>, cx: &mut AsyncWindowContext, content: Content) {
        let _ = this.update(cx, |p, cx| {
            p.content = content;
            cx.notify();
        });
    }

    async fn leave(
        &self,
        this: &WeakEntity<Proto>,
        cx: &mut AsyncWindowContext,
        m0: u64,
        tag: &str,
    ) {
        self.set(this, cx, Content::Empty);
        frames(&self.probe, cx, 2).await;
        if self.args.relief {
            println!("{tag}.relief rendu={:.1}Mo", mem::mb(mem::relief() as u64));
        }
        sleep(cx, 1000).await;
        let m1 = self.log(&format!("{tag}.quitte +1s"));
        sleep(cx, 2000).await;
        let m3 = self.log(&format!("{tag}.quitte +3s"));
        self.detail();
        let d1 = mem::mb(m1) - mem::mb(m0);
        let d3 = mem::mb(m3) - mem::mb(m0);
        println!(
            "{tag}.retour ecart_1s={d1:+.1}Mo ecart_3s={d3:+.1}Mo critere<10Mo : {}",
            verdict(d3 < 10.0)
        );
    }

    async fn case_a(
        &self,
        this: &WeakEntity<Proto>,
        cx: &mut AsyncWindowContext,
    ) -> anyhow::Result<()> {
        let args = &self.args;
        let m0 = self.settle(cx).await;
        let rows: Vec<Row> = (0..assets::THREAD_LEN)
            .map(|i| {
                let (w, h) = assets::thumb_dims(i, args.side);
                Row::Thumb {
                    path: assets::thumb_path(i, args.side, &args.format),
                    w: w as f32,
                    h: h as f32,
                }
            })
            .collect();
        let paths: Vec<String> = rows
            .iter()
            .map(|r| match r {
                Row::Thumb { path, .. } => path.to_string_lossy().into_owned(),
                _ => String::new(),
            })
            .collect();
        let kind = args.cache;
        let relief = args.relief;
        let per_img = args.attach == "img";
        let control = if args.no_images {
            GifMode::Hover
        } else {
            GifMode::Frozen
        };
        let thread =
            cx.new(|cx| Thread::new(rows, kind, control, Vec::new(), relief, per_img, cx))?;
        self.set(this, cx, Content::Thread(thread.clone()));
        frames(&self.probe, cx, 2).await;
        sleep(cx, 300).await;
        self.log("a.fil affiche en haut");
        self.active(this, cx, "fil affiche").await;
        let from = self.probe.stamps.borrow().len();
        let t_scroll = Instant::now();
        let mut last = None;
        let mut still = 0;
        let mut steps = 0;
        let step = px(args.step);
        loop {
            thread.update(cx, |t, cx| {
                t.list.scroll_by(step);
                cx.notify();
            })?;
            frames(&self.probe, cx, 1).await;
            steps += 1;
            let top = thread.read_with(cx, |t, _| t.list.logical_scroll_top())?;
            let key = (top.item_ix, top.offset_in_item);
            if Some(key) == last {
                still += 1;
                if still >= 3 {
                    break;
                }
            } else {
                still = 0;
                last = Some(key);
            }
            if steps > 6000 {
                break;
            }
        }
        let scroll_p95 = p95(&self.probe, from);
        println!(
            "a.defilement pas={steps} duree={:.1}s intervalles {}",
            t_scroll.elapsed().as_secs_f64(),
            intervals(&self.probe, from)
        );
        let peak_scroll = self.peak.get();
        self.log("a.fin du defilement");
        self.detail();
        sleep(cx, 700).await;
        // Missing check: every row placed in the last frame and crossing
        // the visible zone must have had its image served ready in that
        // same frame (the image is then painted by `img()`).
        let (frame, vp, placed, ready, cached) = thread.read_with(cx, |t, cx| {
            (
                t.served.frame.get(),
                t.viewport.get(),
                t.placed.borrow().clone(),
                t.served.ready.borrow().clone(),
                t.cache.len(cx),
            )
        })?;
        if kind == CacheKind::None {
            println!("a.manquantes non verifiable sans cache (pas de sonde)");
        } else {
            let visible: Vec<usize> = placed
                .iter()
                .filter(|(_, (f, b))| *f == frame && b.top() < vp.bottom() && b.bottom() > vp.top())
                .map(|(ix, _)| *ix)
                .collect();
            let missing: Vec<usize> = visible
                .iter()
                .copied()
                .filter(|ix| ready.get(&paths[*ix]) != Some(&frame))
                .collect();
            let mut v = visible.clone();
            v.sort();
            println!(
                "a.a_l_arret visibles={v:?} manquantes={missing:?} : {}",
                verdict(missing.is_empty() && !visible.is_empty())
            );
        }
        println!("a.images_en_cache={cached:?}");
        if let Some(path) = &args.shot {
            shot(path);
        }
        let peak = self.peak.get().max(peak_scroll);
        self.log("a.arret");
        println!(
            "a.pic={:.1}Mo (depart {:.1}Mo) critere<150Mo : {} ; p95={scroll_p95:.2}ms critere<16.7 : {}",
            mem::mb(peak),
            mem::mb(m0),
            verdict(mem::mb(peak) < 150.0),
            verdict(scroll_p95 < 16.7)
        );
        drop(thread);
        self.leave(this, cx, m0, "a").await;
        Ok(())
    }

    async fn case_b(
        &self,
        this: &WeakEntity<Proto>,
        cx: &mut AsyncWindowContext,
    ) -> anyhow::Result<()> {
        let m0 = self.settle(cx).await;
        let big = assets::big_path().to_string_lossy().into_owned();
        let mut shown_ms = Vec::new();
        for i in 0..20 {
            let served = Rc::new(Served::default());
            let kind = self.args.cache;
            let relief = self.args.relief;
            let s2 = served.clone();
            let viewer = cx.new(|cx| Viewer {
                cache: CacheHandle::new(kind, s2, relief, cx),
                served,
            })?;
            let t = Instant::now();
            self.set(this, cx, Content::Viewer(viewer.clone()));
            let mut ok = false;
            while t.elapsed() < Duration::from_secs(3) {
                let ready =
                    viewer.read_with(cx, |v, _| v.served.ready.borrow().contains_key(&big))?;
                if ready {
                    ok = true;
                    break;
                }
                sleep(cx, 1).await;
            }
            shown_ms.push(t.elapsed().as_secs_f64() * 1000.0);
            frames(&self.probe, cx, 2).await;
            if i == 0 {
                self.log("b.0 ouverte");
                self.active(this, cx, "visionneuse").await;
            }
            self.set(this, cx, Content::Empty);
            drop(viewer);
            frames(&self.probe, cx, 2).await;
            if self.args.relief {
                mem::relief();
            }
            self.log(&format!("b.{i} fermee (affichee={ok})"));
        }
        println!(
            "b.ouverture_ms p50={:.1} max={:.1}",
            pct(&shown_ms, 50.0),
            pct(&shown_ms, 100.0)
        );
        sleep(cx, 1000).await;
        let m1 = self.log("b.apres 20 +1s");
        sleep(cx, 2000).await;
        let m3 = self.log("b.apres 20 +3s");
        self.detail();
        println!(
            "b.pic={:.1}Mo ecart_1s={:+.1}Mo ecart_3s={:+.1}Mo critere<10Mo : {}",
            mem::mb(self.peak.get()),
            mem::mb(m1) - mem::mb(m0),
            mem::mb(m3) - mem::mb(m0),
            verdict(mem::mb(m3) - mem::mb(m0) < 10.0)
        );
        Ok(())
    }

    async fn case_c(
        &self,
        this: &WeakEntity<Proto>,
        cx: &mut AsyncWindowContext,
    ) -> anyhow::Result<()> {
        let m0 = self.settle(cx).await;
        let mode = self.args.gif;
        let mut rows = vec![Row::Gifs];
        rows.extend((0..80).map(|_| Row::Text));
        let mut players = Vec::new();
        if matches!(mode, GifMode::Stream | GifMode::HoverStream) {
            let n = if mode == GifMode::Stream {
                assets::GIF_COUNT
            } else {
                1
            };
            for k in 0..n {
                players.push(
                    cx.new(|_| GifPlayer::new(assets::gif_path(k), GIF_SHOWN_W, GIF_SHOWN_H))?,
                );
            }
        }
        let kind = self.args.cache;
        let relief = self.args.relief;
        let per_img = self.args.attach == "img";
        let p2 = players.clone();
        let thread = cx.new(|cx| Thread::new(rows, kind, mode, p2, relief, per_img, cx))?;
        self.set(this, cx, Content::Thread(thread.clone()));
        let from = self.probe.stamps.borrow().len();
        // 100 frames of 40 ms: one full loop plus a margin.
        for i in 0..45 {
            sleep(cx, 100).await;
            if i % 5 == 4 {
                self.log(&format!("c.anime {:.1}s", (i + 1) as f64 / 10.0));
            }
        }
        let anim_p95 = p95(&self.probe, from);
        println!(
            "c.intervalles pendant l'animation {}",
            intervals(&self.probe, from)
        );
        let peak = self.peak.get();
        let (frame, ready, cached) = thread.read_with(cx, |t, cx| {
            (
                t.served.frame.get(),
                t.served.ready.borrow().clone(),
                t.cache.len(cx),
            )
        })?;
        let shown = if mode == GifMode::Stream {
            let mut n = 0;
            for p in &players {
                if p.read_with(cx, |p, _| p.has_frame())? {
                    n += 1;
                }
            }
            n
        } else {
            ready.values().filter(|f| **f + 1 >= frame).count()
        };
        println!("c.gif_dessines={shown}/10 images_en_cache={cached:?}");
        self.active(this, cx, "gif").await;
        println!(
            "c.pic={:.1}Mo (depart {:.1}Mo) critere<150Mo : {} ; p95 animation={anim_p95:.2}ms",
            mem::mb(peak),
            mem::mb(m0),
            verdict(mem::mb(peak) < 150.0)
        );
        thread.update(cx, |t, cx| {
            t.list.scroll_to(ListOffset {
                item_ix: 40,
                offset_in_item: px(0.),
            });
            cx.notify();
        })?;
        frames(&self.probe, cx, 3).await;
        sleep(cx, 1500).await;
        let m_out = self.log("c.gif hors de la zone visible +1.5s");
        let cached = thread.read_with(cx, |t, cx| t.cache.len(cx))?;
        println!(
            "c.hors_vue ecart={:+.1}Mo images_en_cache={cached:?} critere(rendue, <10Mo) : {}",
            mem::mb(m_out) - mem::mb(m0),
            verdict(mem::mb(m_out) - mem::mb(m0) < 10.0)
        );
        drop(thread);
        drop(players);
        self.leave(this, cx, m0, "c").await;
        Ok(())
    }
}

fn start(
    args: Args,
    probe: Rc<Probe>,
    window: &mut Window,
    cx: &mut Context<Proto>,
    opened: Instant,
) -> Task<()> {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(120));
        println!("garde-fou : arret apres 120 s");
        std::process::exit(2);
    });
    cx.spawn_in(window, async move |this, cx| {
        let run = Run {
            args: args.clone(),
            probe,
            peak: mem::Peak::start(),
            t0: Instant::now(),
        };
        run.active(&this, cx, "ouverture").await;
        let result = match args.case {
            Case::A => run.case_a(&this, cx).await,
            Case::B => run.case_b(&this, cx).await,
            Case::C => run.case_c(&this, cx).await,
            Case::Gen | Case::Decode => Ok(()),
        };
        if let Err(error) = result {
            println!("erreur : {error:#}");
        }
        run.active(&this, cx, "fin").await;
        println!(
            "app_vue_active_cumul={:.0}ms desactivations={}",
            run.probe.active_ms.get(),
            run.probe.deactivations.get()
        );
        println!("fenetre_a_l_ecran={:.2}s", opened.elapsed().as_secs_f64());
        let _ = cx.update(|_, cx| cx.quit());
    })
}

#[global_allocator]
static ALLOC: alloc::MaybeMmap = alloc::MaybeMmap {
    on: std::sync::atomic::AtomicBool::new(false),
};

fn main() -> anyhow::Result<()> {
    if std::env::var("T75_ALLOC").as_deref() == Ok("mmap") {
        ALLOC.on.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let args = Args::parse();
    println!(
        "allocateur={}",
        if ALLOC.on.load(std::sync::atomic::Ordering::Relaxed) {
            "mmap>=256Kio"
        } else {
            "systeme"
        }
    );
    match args.case {
        Case::Gen => return assets::generate(),
        Case::Decode => return assets::decode_bench(),
        _ => {}
    }
    println!("args {args:?}");
    let before = mem::footprint();
    println!("memoire avant GPUI={:.1}Mo", mem::mb(before));
    Application::new().run(move |cx: &mut App| {
        println!("activation interdite={}", macos::prohibit_activation());
        let primary = cx.primary_display().map(|d| d.id());
        let displays = cx.displays();
        let display = match args.display {
            Some(i) => displays.get(i).cloned(),
            None => displays
                .iter()
                .rev()
                .find(|d| Some(d.id()) != primary)
                .or(displays.first())
                .cloned(),
        };
        let display_id = display.map(|d| d.id());
        let bounds = Bounds::centered(display_id, size(px(1440.), px(900.)), cx);
        // Non-activating panel above the other windows (GPUI stops drawing
        // a fully covered window), never given the keyboard.
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            focus: false,
            kind: gpui::WindowKind::PopUp,
            display_id,
            ..WindowOptions::default()
        };
        let args = args.clone();
        let opened = Instant::now();
        if let Err(error) = cx.open_window(options, |window, cx| {
            cx.new(|cx| {
                let probe = Rc::new(Probe::default());
                let task = start(args, probe.clone(), window, cx, opened);
                Proto {
                    content: Content::Empty,
                    probe,
                    _task: Some(task),
                }
            })
        }) {
            println!("fenetre impossible a ouvrir : {error}");
            cx.quit();
        }
    });
    Ok(())
}
