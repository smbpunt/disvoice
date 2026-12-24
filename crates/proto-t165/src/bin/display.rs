//! T165 (a) and (f): several videos decoded and displayed. Same layers as the
//! client (`views/video.rs`, `views/viewer.rs`): one decoding thread per
//! video, last image wins, an entity per image, a layer above a cached root.
//! Synthetic streams, no network, no capture.
//!
//! `--headless` opens no window: it decodes, then does on the main thread,
//! sixty times a second, the copy the interface thread would do.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

use clap::{Parser, ValueEnum};
use disvoice_client_core::media::{EncoderTarget, FrameSize, VideoFrame};
use disvoice_platform::share::{video_decoder, video_encoder};
use gpui::{
    AnyElement, AnyView, App, AppContext as _, Application, Bounds, Context, Element, ElementId,
    Entity, GlobalElementId, InspectorElementId, IntoElement, LayoutId, ObjectFit,
    ParentElement as _, Pixels, Render, RenderImage, Style, StyleRefinement, Styled as _,
    StyledImage as _, Task, Window, WindowBounds, WindowOptions, canvas, div, img, px, rgb, size,
};
use proto_t165::{synth, wait_until};
use proto_t165_sys::stats::Samples;
use proto_t165_sys::usage::{Reading, memory_mib, thread_time};
use tokio::sync::watch;

#[derive(Parser, Clone)]
struct Args {
    #[arg(long, default_value_t = 600)]
    seconds: u64,
    #[arg(long, default_value_t = 3)]
    shares: usize,
    #[arg(long, default_value_t = 15)]
    webcams: usize,
    /// Light versions: shares 540p15, webcams 360p15.
    #[arg(long)]
    light: bool,
    /// Webcams alone in light version.
    #[arg(long)]
    light_webcams: bool,
    /// Where the image is prepared for the display.
    #[arg(long, value_enum, default_value_t = Way::Today)]
    way: Way,
    #[arg(long)]
    headless: bool,
}

#[derive(Clone, Copy, PartialEq, Debug, ValueEnum)]
enum Way {
    /// macOS: copied by the interface thread; Windows: like `image`.
    Today,
    /// macOS: copied by the decoding thread, given ready to the interface.
    Beforehand,
    /// macOS: same, in four buffers per video used in turn, so that the
    /// texture cache of GPUI meets the same ones again.
    Ring,
    /// BGRA converted in the background, then the atlas of GPUI (Windows).
    Image,
}

/// Image published by a decoding thread.
#[derive(Clone)]
enum Published {
    Frame(Arc<VideoFrame>),
    #[cfg(target_os = "macos")]
    Ready(Ready),
}

#[cfg(target_os = "macos")]
#[derive(Clone)]
struct Ready(disvoice_platform::share::CVPixelBuffer);
// SAFETY: CF object with an atomic counter; written by one thread before it
// is published, only read afterwards.
#[cfg(target_os = "macos")]
unsafe impl Send for Ready {}
// SAFETY: same.
#[cfg(target_os = "macos")]
unsafe impl Sync for Ready {}

type Feed = watch::Receiver<Option<(u64, Published)>>;

/// Counters of one video.
#[derive(Default)]
struct Counters {
    fed: AtomicU64,
    lost_before: AtomicU64,
    decoded: AtomicU64,
    errors: AtomicU64,
    painted: AtomicU64,
}

struct Video {
    share: bool,
    feed: Feed,
    counters: Arc<Counters>,
}

/// Measures taken by the interface thread.
#[derive(Default)]
struct Ui {
    /// Copy of one image.
    copy: Samples,
    /// All that one pass of the main loop did.
    pass: Samples,
    /// One drawing: from the render of the layer to the end of its paint.
    draw: Samples,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::default();
    static DRAWN_AT: Cell<Option<Instant>> = const { Cell::new(None) };
}

struct Stream {
    images: Vec<Vec<u8>>,
    rate: u32,
}

fn stream(source: &synth::Loop, bitrate: u32, rate: u32) -> Arc<Stream> {
    let mut encoder = video_encoder().expect("encoder");
    let target = EncoderTarget {
        bitrate_kbps: bitrate,
        max_bitrate_kbps: bitrate * 3 / 2,
        frame_rate: rate,
    };
    let images = synth::encode_stream(&mut *encoder, source, target, rate as usize * 10);
    println!(
        "stream {}x{} at {rate}: {} images, {:.0} kbit/s",
        source.size.width(),
        source.size.height(),
        images.len(),
        images.iter().map(Vec::len).sum::<usize>() as f64 * 8.0 / 10_000.0
    );
    Arc::new(Stream { images, rate })
}

/// One video: a thread that feeds it at its rate, a thread that decodes.
fn play(stream: Arc<Stream>, index: usize, share: bool, way: Way, stop: Arc<AtomicBool>) -> Video {
    let (queue, received) = sync_channel::<(u64, usize)>(8);
    let (latest, feed) = watch::channel(None);
    let counters = Arc::new(Counters::default());
    let mine = Arc::clone(&counters);
    let images = Arc::clone(&stream);
    std::thread::spawn(move || {
        let start = Instant::now() + Duration::from_millis(137) * index as u32;
        let mut number = 0u64;
        while !stop.load(Ordering::Relaxed) {
            wait_until(start + Duration::from_secs_f64(number as f64 / f64::from(images.rate)));
            mine.fed.fetch_add(1, Ordering::Relaxed);
            // The real session would wait for a key frame; here the loss
            // alone is counted.
            if queue.try_send((number, number as usize % images.images.len())).is_err() {
                mine.lost_before.fetch_add(1, Ordering::Relaxed);
            }
            number += 1;
        }
    });
    let mine = Arc::clone(&counters);
    std::thread::spawn(move || {
        let mut decoder = video_decoder().expect("decoder");
        let mut ring = Ring::default();
        while let Ok((number, image)) = received.recv() {
            match decoder.decode(&stream.images[image]) {
                Ok(Some(frame)) => {
                    mine.decoded.fetch_add(1, Ordering::Relaxed);
                    latest.send_replace(Some((number + 1, publish(frame, way, &mut ring))));
                }
                Ok(None) => {}
                Err(_) => {
                    mine.errors.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    });
    Video {
        share,
        feed,
        counters,
    }
}

#[derive(Default)]
struct Ring {
    #[cfg(target_os = "macos")]
    buffers: Vec<Ready>,
    next: usize,
}

#[cfg(target_os = "macos")]
impl Ring {
    fn take(&mut self, frame: &VideoFrame) -> Ready {
        self.next = (self.next + 1) % 4;
        if let Some(ready) = self.buffers.get(self.next) {
            disvoice_platform::share::refill_video_surface(frame, &ready.0).expect("surface");
            return ready.clone();
        }
        let ready = Ready(disvoice_platform::share::video_surface(frame).expect("surface"));
        self.next = self.buffers.len();
        self.buffers.push(ready.clone());
        ready
    }
}

fn publish(frame: VideoFrame, way: Way, ring: &mut Ring) -> Published {
    #[cfg(target_os = "macos")]
    if way == Way::Beforehand {
        let ready = disvoice_platform::share::video_surface(&frame).expect("surface");
        return Published::Ready(Ready(ready));
    }
    #[cfg(target_os = "macos")]
    if way == Way::Ring {
        return Published::Ready(ring.take(&frame));
    }
    let _ = (way, ring.next);
    Published::Frame(Arc::new(frame))
}

fn videos(args: &Args, stop: &Arc<AtomicBool>) -> Vec<Video> {
    let size = |w, h| FrameSize::new(w, h).unwrap();
    let share = if args.light {
        stream(&synth::screen(size(960, 540), 60), 800, 15)
    } else {
        stream(&synth::screen(FrameSize::FULL_HD, 60), 4_000, 30)
    };
    let webcam = if args.light || args.light_webcams {
        stream(&synth::webcam(size(640, 360), 60), 300, 15)
    } else {
        stream(&synth::webcam(size(1280, 720), 60), 1_500, 30)
    };
    (0..args.shares + args.webcams)
        .map(|index| {
            let is_share = index < args.shares;
            let stream = if is_share { &share } else { &webcam };
            play(Arc::clone(stream), index, is_share, args.way, Arc::clone(stop))
        })
        .collect()
}

/// Image ready to draw.
enum Picture {
    #[cfg(target_os = "macos")]
    Surface(disvoice_platform::share::CVPixelBuffer),
    Image(Arc<RenderImage>),
}

fn to_image(frame: &VideoFrame) -> Arc<RenderImage> {
    let mut bgra = Vec::new();
    frame.write_bgra(&mut bgra);
    let size = frame.size();
    let image = image::RgbaImage::from_raw(size.width(), size.height(), bgra).expect("size");
    Arc::new(RenderImage::new([image::Frame::new(image)]))
}

/// Copy done on the interface thread, timed.
fn to_picture(published: &Published) -> Picture {
    match published {
        #[cfg(target_os = "macos")]
        Published::Frame(frame) => {
            let begin = Instant::now();
            let buffer = disvoice_platform::share::video_surface(frame).expect("surface");
            UI.with_borrow_mut(|ui| ui.copy.push(begin.elapsed()));
            Picture::Surface(buffer)
        }
        #[cfg(not(target_os = "macos"))]
        Published::Frame(frame) => Picture::Image(to_image(frame)),
        #[cfg(target_os = "macos")]
        Published::Ready(ready) => Picture::Surface(ready.0.clone()),
    }
}

/// Copy of `VideoSurface` (`crates/client/src/views/video.rs`).
struct Pane {
    picture: Option<Picture>,
    number: u64,
    painted: Rc<Cell<u64>>,
    counters: Arc<Counters>,
    _feed: Task<()>,
}

impl Pane {
    fn new(mut feed: Feed, counters: Arc<Counters>, way: Way, window: &Window, cx: &mut Context<Self>) -> Self {
        let as_image = way == Way::Image || !cfg!(target_os = "macos");
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                let published = feed.borrow_and_update().clone();
                if let Some((number, published)) = published {
                    let image = match &published {
                        Published::Frame(frame) if as_image => {
                            let frame = Arc::clone(frame);
                            Some(cx.background_spawn(async move { to_image(&frame) }).await)
                        }
                        _ => None,
                    };
                    let shown = this.update_in(cx, |this: &mut Self, window, cx| {
                        let next = match image {
                            Some(image) => Picture::Image(image),
                            None => to_picture(&published),
                        };
                        if let Some(Picture::Image(old)) = this.picture.replace(next) {
                            let _ = window.drop_image(old);
                        }
                        this.number = number;
                        cx.notify();
                    });
                    if shown.is_err() {
                        break;
                    }
                }
                if feed.changed().await.is_err() {
                    break;
                }
            }
        });
        Self {
            picture: None,
            number: 0,
            painted: Rc::default(),
            counters,
            _feed: task,
        }
    }
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.picture.is_some() && self.painted.replace(self.number) != self.number {
            self.counters.painted.fetch_add(1, Ordering::Relaxed);
        }
        let content: Option<AnyElement> = self.picture.as_ref().map(|picture| match picture {
            #[cfg(target_os = "macos")]
            Picture::Surface(buffer) => gpui::surface(buffer.clone())
                .object_fit(ObjectFit::Contain)
                .size_full()
                .into_any_element(),
            Picture::Image(image) => img(Arc::clone(image))
                .object_fit(ObjectFit::Contain)
                .size_full()
                .into_any_element(),
        });
        div().flex().size_full().bg(rgb(0)).children(content)
    }
}

type Slot = Rc<Cell<Option<Bounds<Pixels>>>>;

/// The application under the videos: here, only their empty places.
struct Root {
    slots: Vec<(bool, Slot)>,
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let place = |slot: &Slot| {
            let slot = Rc::clone(slot);
            div().flex_1().m(px(3.)).bg(rgb(0x303040)).child(
                canvas(move |bounds, _, _| slot.set(Some(bounds)), |_, _, _, _| {}).size_full(),
            )
        };
        let of = |share: bool| {
            self.slots
                .iter()
                .filter(move |(kind, _)| *kind == share)
                .map(|(_, slot)| slot)
                .collect::<Vec<_>>()
        };
        let row = |slots: &[&Slot]| div().flex().flex_1().children(slots.iter().map(|slot| place(slot)));
        let shares = of(true);
        let webcams = of(false);
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x202028))
            .children((!shares.is_empty()).then(|| row(&shares)))
            .children(webcams.chunks(8).map(row).collect::<Vec<_>>())
            .child("T165 (a): the window closes by itself, please leave it in sight")
            .text_color(rgb(0xffffff))
    }
}

/// Copy of the layer of `ShareViewer`, with several rectangles.
struct Layer {
    panes: Vec<(Slot, Entity<Pane>)>,
}

impl Render for Layer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        DRAWN_AT.set(Some(Instant::now()));
        div()
            .absolute()
            .inset_0()
            .children(self.panes.iter().map(|(slot, pane)| InSlot {
                slot: Rc::clone(slot),
                pane: pane.clone(),
                child: None,
            }))
            .child(canvas(
                |_, _, _| {},
                |_, _, _, _| {
                    if let Some(begin) = DRAWN_AT.take() {
                        UI.with_borrow_mut(|ui| ui.draw.push(begin.elapsed()));
                    }
                },
            ))
    }
}

struct InSlot {
    slot: Slot,
    pane: Entity<Pane>,
    child: Option<AnyElement>,
}

impl IntoElement for InSlot {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for InSlot {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.request_layout(Style::default(), [], cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child = self.slot.get().map(|place| {
            let mut child = div()
                .w(place.size.width)
                .h(place.size.height)
                .child(self.pane.clone())
                .into_any_element();
            child.prepaint_as_root(place.origin, place.size.into(), window, cx);
            child
        });
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = &mut self.child {
            child.paint(window, cx);
        }
    }
}

struct Shell {
    root: Entity<Root>,
    layer: Entity<Layer>,
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let root = AnyView::from(self.root.clone())
            .cached(StyleRefinement::default().absolute().inset_0().size_full());
        div().relative().size_full().child(root).child(self.layer.clone())
    }
}

/// What is read every ten seconds, and at the end.
struct Watcher {
    videos: Vec<(bool, Arc<Counters>)>,
    start: Instant,
    reading: Reading,
    main: Duration,
    last: (Instant, Reading, Duration),
    probe: Arc<std::sync::Mutex<Samples>>,
}

impl Watcher {
    fn new(videos: &[Video], probe: Arc<std::sync::Mutex<Samples>>) -> Self {
        let now = (Instant::now(), Reading::now(), thread_time());
        Self {
            videos: videos.iter().map(|v| (v.share, Arc::clone(&v.counters))).collect(),
            start: now.0,
            reading: now.1,
            main: now.2,
            last: now,
            probe,
        }
    }

    fn total(&self, of: impl Fn(&Counters) -> &AtomicU64) -> u64 {
        self.videos.iter().map(|(_, c)| of(c).load(Ordering::Relaxed)).sum()
    }

    /// On the interface thread only: it reads its own processor time.
    fn line(&mut self) {
        let (at, reading, main) = self.last;
        let (process, machine) = reading.since();
        let used = (thread_time() - main).as_secs_f64() / at.elapsed().as_secs_f64() * 100.0;
        println!(
            "{:>4} s  memory {:.0} MiB  process {process:.0} %  interface thread {used:.0} %  machine {machine:.0} %  decoded {}  painted {}  lost {}",
            self.start.elapsed().as_secs(),
            memory_mib(),
            self.total(|c| &c.decoded),
            self.total(|c| &c.painted),
            self.total(|c| &c.lost_before),
        );
        self.last = (Instant::now(), Reading::now(), thread_time());
    }

    fn summary(&self) {
        let (process, machine) = self.reading.since();
        let wall = self.start.elapsed().as_secs_f64();
        let used = (thread_time() - self.main).as_secs_f64() / wall * 100.0;
        println!("== {wall:.0} s: process {process:.0} % of a core, interface thread {used:.0} %, machine {machine:.0} %, memory {:.0} MiB", memory_mib());
        for share in [true, false] {
            let sum = |of: fn(&Counters) -> &AtomicU64| -> u64 {
                self.videos.iter().filter(|v| v.0 == share).map(|(_, c)| of(c).load(Ordering::Relaxed)).sum()
            };
            let (fed, decoded, painted) = (sum(|c| &c.fed), sum(|c| &c.decoded), sum(|c| &c.painted));
            println!(
                "{}: fed {fed}, lost before the decoder {}, errors {}, decoded {decoded}, painted {painted} ({:.2} % of the decoded never painted)",
                if share { "shares " } else { "webcams" },
                sum(|c| &c.lost_before),
                sum(|c| &c.errors),
                100.0 * decoded.saturating_sub(painted) as f64 / decoded.max(1) as f64
            );
        }
        UI.with_borrow(|ui| {
            println!("copy of one image, ms:       {}", ui.copy.line());
            println!("one drawing, ms:             {}", ui.draw.line());
            println!("one pass of the main loop:   {}; over 8 ms: {:.2} %", ui.pass.line(), ui.pass.above(8.0));
        });
        let probe = self.probe.lock().unwrap();
        println!("wait of a task sent to it:   {}; over 8 ms: {:.2} %", probe.line(), probe.above(8.0));
    }
}

fn main() {
    let args = Args::parse();
    println!("way {:?}, {} shares, {} webcams, light {}", args.way, args.shares, args.webcams, args.light);
    let stop = Arc::new(AtomicBool::new(false));
    if args.headless {
        let videos = videos(&args, &stop);
        headless(&args, videos);
    } else {
        with_window(args, stop);
    }
}

fn headless(args: &Args, videos: Vec<Video>) {
    let mut watcher = Watcher::new(&videos, Arc::default());
    let mut panes: Vec<(Video, Option<Picture>)> = videos.into_iter().map(|v| (v, None)).collect();
    let start = Instant::now();
    for tick in 1..=args.seconds * 60 {
        wait_until(start + Duration::from_secs_f64(tick as f64 / 60.0));
        let begin = Instant::now();
        for (video, picture) in &mut panes {
            if video.feed.has_changed().unwrap_or(false) {
                let published = video.feed.borrow_and_update().clone();
                if let Some((_, published)) = published {
                    *picture = Some(to_picture(&published));
                    video.counters.painted.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        UI.with_borrow_mut(|ui| ui.pass.push(begin.elapsed()));
        if tick % 600 == 0 {
            watcher.line();
        }
    }
    watcher.summary();
}

fn with_window(args: Args, stop: Arc<AtomicBool>) {
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1500.), px(860.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..WindowOptions::default()
        };
        let videos = videos(&args, &stop);
        let probe: Arc<std::sync::Mutex<Samples>> = Arc::default();
        let watcher = Watcher::new(&videos, Arc::clone(&probe));
        let way = args.way;
        cx.open_window(options, move |window, cx| {
            proto_t165_sys::windows_facts::raise(proto_t165::view::system_handle(window));
            let slots: Vec<(bool, Slot)> = videos.iter().map(|v| (v.share, Slot::default())).collect();
            let panes = videos
                .into_iter()
                .zip(&slots)
                .map(|(video, (_, slot))| {
                    let pane = cx.new(|cx| Pane::new(video.feed, video.counters, way, window, cx));
                    (Rc::clone(slot), pane)
                })
                .collect();
            let root = cx.new(|_| Root { slots });
            let layer = cx.new(|_| Layer { panes });
            cx.new(|_| Shell { root, layer })
        })
        .expect("window");
        proto_t165_sys::usage::watch_main_loop(|busy| {
            UI.with_borrow_mut(|ui| ui.pass.push(busy));
        });
        follow(cx, args.seconds, watcher, probe);
        cx.activate(false);
    });
}

/// Sends a small task to the interface thread every 5 ms and measures how
/// long it waits; prints a line every ten seconds; leaves at the end.
fn follow(cx: &mut App, seconds: u64, mut watcher: Watcher, probe: Arc<std::sync::Mutex<Samples>>) {
    let (sender, mut asked) = tokio::sync::mpsc::unbounded_channel::<Instant>();
    std::thread::spawn(move || {
        while sender.send(Instant::now()).is_ok() {
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let start = Instant::now();
    cx.spawn(async move |cx| {
        let mut next = 10;
        while let Some(sent) = asked.recv().await {
            probe.lock().unwrap().push(sent.elapsed());
            if start.elapsed().as_secs() >= next {
                next += 10;
                watcher.line();
            }
            if start.elapsed().as_secs() >= seconds {
                watcher.summary();
                let _ = cx.update(|cx| cx.quit());
                break;
            }
        }
    })
    .detach();
}
