//! Throwaway prototype of V1.7 (T100): what profile photos cost in the
//! thread and the member list, through the window's `PictureCache` of
//! V1.6 (the real file, included as it is).
//!
//! ```text
//! cargo run --release -p disvoice-client --example proto_avatars -- --avatars initials
//! cargo run --release -p disvoice-client --example proto_avatars -- --avatars photos
//! cargo run --release -p disvoice-client --example proto_avatars -- --avatars photos --small 72
//! cargo run --release -p disvoice-client --example proto_avatars -- --avatars photos --small 72 --shared
//! cargo run --release -p disvoice-client --example proto_avatars -- --avatars photos --small 72 --shared --grouped
//! ```
//!
//! The thread is scrolled end to end by code (`ListState::scroll_to`, one
//! step per draw), then left. No system event is ever sent; the window
//! never takes the keyboard (accessory application, `focus: false`,
//! activation handed back at each draw) and closes itself at the end.

#[path = "../../src/views/attachments/cache.rs"]
#[allow(dead_code)]
mod cache;
mod macos;
mod mem;
mod offline;
mod photos;
mod view;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use clap::Parser;
use disvoice_client_core::app::PictureUse;
use gpui::{
    App, AppContext as _, Application, AsyncWindowContext, Bounds, Entity, ListAlignment,
    ListOffset, ListState, Pixels, SharedString, WeakEntity, WindowBounds, WindowOptions, px, size,
};

use cache::{PictureCache, Source, SourceKind};
use photos::Data;
use view::{Mode, Place, Placed, Probe, Proto, key};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
enum Avatars {
    /// Witness: initials only.
    Initials,
    /// Photos through the window's `PictureCache`.
    Photos,
}

#[derive(Parser, Clone, Debug)]
struct Args {
    #[arg(long, value_enum)]
    avatars: Avatars,
    /// Fallback 1: each photo decoded and reduced to this side (px)
    /// before it is given to the cache (72 = twice 36).
    #[arg(long)]
    small: Option<u32>,
    /// Fallback 2: one decoded image per member, for the thread and the
    /// list.
    #[arg(long)]
    shared: bool,
    /// Fallback 3: no avatar on a message that follows one of the same
    /// author.
    #[arg(long)]
    grouped: bool,
    /// Pixels scrolled per draw.
    #[arg(long, default_value_t = 60.0)]
    step: f32,
    /// Wait before the starting figure, in ms.
    #[arg(long, default_value_t = 2000)]
    settle_ms: u64,
    /// Screenshot of the prototype's window only, at rest after the
    /// scroll (PNG).
    #[arg(long)]
    shot: Option<PathBuf>,
    /// No window: the photos decoded by the cache's own decoder
    /// (`decode_still`) into `RenderImage`s, held as the cache would hold
    /// them (thread rows on screen + member list), then dropped. What
    /// does not depend on a draw (the atlas copy is not counted).
    #[arg(long)]
    offline: bool,
}

/// Longest the prototype may live.
const GUARD: Duration = Duration::from_secs(60);

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    println!("args {args:?}");
    println!("charge machine {}", load());
    let data = Rc::new(photos::make(args.small)?);
    if args.offline {
        return offline::run(&data, args.shared);
    }
    std::thread::spawn(|| {
        std::thread::sleep(GUARD);
        println!("garde-fou : arrêt après {} s", GUARD.as_secs());
        std::process::exit(2);
    });
    Application::new().run(move |cx: &mut App| {
        println!("application accessoire={}", macos::accessory());
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            focus: false,
            ..WindowOptions::default()
        };
        let opened = Instant::now();
        let result = cx.open_window(options, |window, cx| {
            cx.new(|cx| {
                let cache = PictureCache::new(cx.entity_id(), cx);
                let mode = Mode {
                    photos: args.avatars == Avatars::Photos,
                    shared: args.shared,
                    grouped: args.grouped,
                };
                cache.update(cx, |cache, _| cache.set_sources(sources(&data, mode)));
                let list = ListState::new(data.messages.len(), ListAlignment::Top, px(600.));
                let mut proto = Proto {
                    data: Rc::clone(&data),
                    mode,
                    cache: cache.clone(),
                    list: list.clone(),
                    showing: false,
                    frame: Rc::new(Cell::new(0)),
                    placed: Rc::default(),
                    viewports: Rc::default(),
                    probe: Rc::new(Probe::default()),
                    task: None,
                };
                let run = Run {
                    args: args.clone(),
                    mode,
                    probe: Rc::clone(&proto.probe),
                    peak: mem::Peak::start(),
                    list,
                    cache,
                    placed: Rc::clone(&proto.placed),
                    viewports: Rc::clone(&proto.viewports),
                    frame: Rc::clone(&proto.frame),
                    data: Rc::clone(&data),
                    opened,
                };
                proto.task = Some(cx.spawn_in(window, async move |this, cx| {
                    run.all(&this, cx).await;
                    println!(
                        "fenetre_a_l_ecran={:.2}s",
                        run.opened.elapsed().as_secs_f64()
                    );
                    run.peak.stop();
                    let _ = cx.update(|_, cx| cx.quit());
                }));
                proto
            })
        });
        if let Err(error) = result {
            println!("fenêtre impossible à ouvrir : {error}");
            cx.quit();
        }
    });
    Ok(())
}

/// The bytes offered to the cache, by key, as the real views do
/// (`attachments::sources`): the photo as received, or reduced
/// (fallback 1).
fn sources(data: &Data, mode: Mode) -> HashMap<SharedString, Source> {
    let mut sources = HashMap::new();
    for (i, member) in data.members.iter().enumerate() {
        let bytes = member.small.clone().unwrap_or_else(|| member.photo.clone());
        for place in [Place::Thread, Place::Members] {
            sources.insert(
                key(mode, place, i),
                Source {
                    bytes: Arc::clone(&bytes),
                    kind: SourceKind::Still(PictureUse::Thumbnail),
                },
            );
        }
    }
    sources
}

struct Run {
    args: Args,
    mode: Mode,
    probe: Rc<Probe>,
    peak: mem::Peak,
    list: ListState,
    cache: Entity<PictureCache>,
    placed: Placed,
    viewports: Rc<RefCell<HashMap<Place, Bounds<Pixels>>>>,
    frame: Rc<Cell<u64>>,
    data: Rc<Data>,
    opened: Instant,
}

/// Figures of the scroll.
struct Scroll {
    steps: u32,
    gaps: Vec<f64>,
    /// Steps after which no draw came within 500 ms.
    undrawn: u32,
    paints: u64,
    seconds: f64,
}

fn percentile(values: &[f64], rank: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    match sorted.len() {
        0 => f64::NAN,
        len => sorted[((rank / 100.0) * (len - 1) as f64).round() as usize],
    }
}

async fn sleep(cx: &AsyncWindowContext, ms: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(ms))
        .await;
}

fn mem_line(label: &str) -> (u64, u64) {
    let (footprint, resident) = mem::now();
    println!(
        "mem {label} : empreinte={:.1}Mo rss={:.1}Mo",
        mem::mb(footprint),
        mem::mb(resident)
    );
    (footprint, resident)
}

impl Run {
    /// Waits for `count` more draws, at most 500 ms; whether they came.
    async fn frames(&self, cx: &AsyncWindowContext, count: u64) -> bool {
        let target = self.probe.paints.get() + count;
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_millis(500) {
            if self.probe.paints.get() >= target {
                return true;
            }
            sleep(cx, 1).await;
        }
        false
    }

    fn redraw(&self, this: &WeakEntity<Proto>, cx: &mut AsyncWindowContext) {
        let _ = this.update(cx, |_, cx| cx.notify());
    }

    fn state(&self, label: &str) -> (bool, bool) {
        let (visible, key) = macos::visibility();
        println!(
            "etat {label} : fenetre_visible={visible} fenetre_cle={key} app_active={} premier_plan={:?} activations_rendues={}",
            macos::is_active(),
            macos::front_app(),
            self.probe.activations.get()
        );
        (visible, key)
    }

    async fn all(&self, this: &WeakEntity<Proto>, cx: &mut AsyncWindowContext) {
        self.frames(cx, 3).await;
        let (visible_open, _) = self.state("ouverture");
        sleep(cx, self.args.settle_ms).await;
        let start = mem_line("depart (fenetre vide)");
        self.peak.reset();
        let _ = this.update(cx, |proto, cx| {
            proto.showing = true;
            cx.notify();
        });
        self.frames(cx, 2).await;
        sleep(cx, 300).await;
        mem_line("fil affiche en haut");
        let (visible_shown, _) = self.state("fil affiche");
        let scroll = self.scroll(this, cx).await;
        let p95 = percentile(&scroll.gaps, 95.0);
        println!(
            "defilement pas={} dessins={} sans_dessin={} duree={:.1}s intervalles n={} p50={:.2} p95={p95:.2} max={:.2} ms",
            scroll.steps,
            scroll.paints,
            scroll.undrawn,
            scroll.seconds,
            scroll.gaps.len(),
            percentile(&scroll.gaps, 50.0),
            percentile(&scroll.gaps, 100.0)
        );
        sleep(cx, 700).await;
        self.redraw(this, cx);
        self.frames(cx, 2).await;
        let (missing, checked) = self.missing(cx);
        let (held, sides) = self.held(cx);
        let (visible_stop, _) = self.state("arret");
        if let Some(path) = &self.args.shot {
            let path = path.clone();
            let done = cx
                .background_executor()
                .spawn(async move { shot(&path) })
                .await;
            println!("capture {done}");
        }
        let peak = self.peak.get();
        mem_line("arret");
        let _ = this.update(cx, |proto, cx| {
            proto.showing = false;
            cx.notify();
        });
        self.frames(cx, 3).await;
        sleep(cx, 1000).await;
        let back_1s = mem_line("fil quitte +1s");
        sleep(cx, 2000).await;
        let back_3s = mem_line("fil quitte +3s");
        let (held_after, _) = self.held(cx);
        let drawn = visible_open
            && visible_shown
            && visible_stop
            && scroll.undrawn == 0
            && scroll.paints >= u64::from(scroll.steps);
        let mb = |v: u64| mem::mb(v);
        println!(
            "RESULTAT avatars={:?} small={:?} shared={} grouped={} | depart empreinte={:.1} rss={:.1} | pic empreinte={:.1} ({:+.1}) rss={:.1} ({:+.1}) | quitte+3s empreinte={:.1} ({:+.1}) rss={:.1} ({:+.1}) [+1s rss {:+.1}] | p95={p95:.2}ms dessins={} pas={} | manquantes={missing}/{checked} | en_cache_a_l_arret={held} cotes_decodes={sides:?} en_cache_apres={held_after} | dessin={}",
            self.args.avatars,
            self.args.small,
            self.mode.shared,
            self.mode.grouped,
            mb(start.0),
            mb(start.1),
            mb(peak.0),
            mb(peak.0) - mb(start.0),
            mb(peak.1),
            mb(peak.1) - mb(start.1),
            mb(back_3s.0),
            mb(back_3s.0) - mb(start.0),
            mb(back_3s.1),
            mb(back_3s.1) - mb(start.1),
            mb(back_1s.1) - mb(start.1),
            scroll.paints,
            scroll.steps,
            if drawn { "valide" } else { "NON VALIDE" },
        );
    }

    /// Jumps to the top, then scrolls down by code, `step` px per draw,
    /// to the end (as the T83 measure: the offset is carried item by
    /// item with their measured heights).
    async fn scroll(&self, this: &WeakEntity<Proto>, cx: &mut AsyncWindowContext) -> Scroll {
        let list = self.list.clone();
        let (mut item, mut offset) = (0, 0.0_f32);
        list.scroll_to(ListOffset {
            item_ix: 0,
            offset_in_item: Pixels::ZERO,
        });
        self.redraw(this, cx);
        self.frames(cx, 2).await;
        let from = self.probe.stamps.borrow().len();
        let paints = self.probe.paints.get();
        let begun = Instant::now();
        let (mut steps, mut still, mut last, mut undrawn, mut missed) = (0, 0, None, 0, 0);
        while item < list.item_count() && steps < 3000 && still < 3 && missed < 3 {
            offset += self.args.step;
            while let Some(bounds) = list.bounds_for_item(item)
                && offset >= f32::from(bounds.size.height)
                && item < list.item_count()
            {
                offset -= f32::from(bounds.size.height);
                item += 1;
            }
            list.scroll_to(ListOffset {
                item_ix: item,
                offset_in_item: px(offset),
            });
            self.redraw(this, cx);
            if self.frames(cx, 1).await {
                missed = 0;
            } else {
                undrawn += 1;
                missed += 1;
            }
            steps += 1;
            let at = Some(list.scroll_px_offset_for_scrollbar().y);
            if at == last {
                still += 1;
            } else {
                (still, last) = (0, at);
            }
        }
        let stamps = self.probe.stamps.borrow();
        let gaps = stamps[from.min(stamps.len())..]
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).as_secs_f64() * 1000.0)
            .collect();
        Scroll {
            steps,
            gaps,
            undrawn,
            paints: self.probe.paints.get() - paints,
            seconds: begun.elapsed().as_secs_f64(),
        }
    }

    /// Every photo placed by the last draw in a visible zone must be
    /// ready in the cache. (missing, checked)
    fn missing(&self, cx: &mut AsyncWindowContext) -> (usize, usize) {
        let frame = self.frame.get();
        let viewports = self.viewports.borrow().clone();
        let placed = self.placed.borrow().clone();
        let mut asked: Vec<((Place, usize), SharedString)> = placed
            .into_iter()
            .filter_map(|(at, (drawn, bounds, key))| {
                let zone = viewports.get(&at.0)?;
                let visible =
                    drawn == frame && bounds.top() < zone.bottom() && bounds.bottom() > zone.top();
                visible.then_some((at, key?))
            })
            .collect();
        asked.sort_by_key(|(at, _)| (at.0 == Place::Members, at.1));
        let cache = self.cache.clone();
        let missing: Vec<(Place, usize)> = cx
            .update(|_, cx| {
                let cache = cache.read(cx);
                asked
                    .iter()
                    .filter(|(_, key)| cache.decoded_size(key).is_none())
                    .map(|(at, _)| *at)
                    .collect()
            })
            .unwrap_or_default();
        println!(
            "a_l_arret photos_visibles={} manquantes={missing:?}",
            asked.len()
        );
        (missing.len(), asked.len())
    }

    /// Decoded photos held by the cache, and their sides.
    fn held(&self, cx: &mut AsyncWindowContext) -> (usize, Vec<(u64, u64)>) {
        let keys: Vec<SharedString> = (0..self.data.members.len())
            .flat_map(|i| {
                [Place::Thread, Place::Members]
                    .into_iter()
                    .map(move |place| (place, i))
            })
            .map(|(place, i)| key(self.mode, place, i))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let cache = self.cache.clone();
        cx.update(|_, cx| {
            let cache = cache.read(cx);
            let sizes: Vec<(u64, u64)> = keys
                .iter()
                .filter_map(|key| cache.decoded_size(key))
                .collect();
            let mut sides = sizes.clone();
            sides.sort_unstable();
            sides.dedup();
            (sizes.len(), sides)
        })
        .unwrap_or_default()
    }
}

/// Screenshot of the prototype's own window only (`screencapture -l`),
/// nothing moved, no sound.
fn shot(path: &std::path::Path) -> String {
    let Some(id) = macos::window_number() else {
        return "impossible : numero de fenetre introuvable".to_owned();
    };
    let status = Command::new("screencapture")
        .args(["-x", "-o", "-l", &id.to_string()])
        .arg(path)
        .status();
    format!("fenetre={id} {} : {status:?}", path.display())
}

/// Load averages of the machine.
fn load() -> String {
    Command::new("sysctl")
        .args(["-n", "vm.loadavg"])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_default()
}
