//! Hidden `--measure-pictures` mode (T83): the real views on the
//! measuring thread of `client-core` (200 messages, 400 px thumbnails,
//! JPEG and PNG in turn), driven by code only. No event of the system is
//! sent: the thread scrolls by `ListState::scroll_to`, the viewer and the
//! GIF are driven by intents. The window does not take the keyboard
//! (`focus: false`, never activated) and closes itself at the end,
//! or after `SCENARIO_LIMIT`; the
//! figures go to the file given with `--measure-out`.

mod machine;
mod photos;
mod scenarios;
mod selection;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use disvoice_client_core::app::{AppHandle, MeasureCase, launch_measure};
use gpui::{
    App, AppContext as _, Application, Bounds, Context, Entity, IntoElement, ParentElement as _,
    Render, Styled as _, Window, WindowBounds, WindowOptions, canvas, div, point, px, size,
};

use tracing_subscriber::Layer as _;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::shell::Shell;
use crate::{fonts, icons, theme, views};

/// Place and size of the measuring window: the thread shows two or
/// three thumbnails at once.
const WINDOW_CORNER: f32 = 40.;
const WINDOW_SIZE: (f32, f32) = (900., 860.);
/// Longest a scenario may run before the window closes all the same.
const SCENARIO_LIMIT: Duration = Duration::from_secs(90);

/// What is measured, each in a fresh process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Scenario {
    /// The thread scrolled end to end then left, thumbnails never served.
    Witness,
    /// The thread scrolled end to end then left.
    Thread,
    /// The viewer opened and closed 20 times on a 2560 px photo.
    Viewer,
    /// An animated GIF under the pointer, then left.
    Gif,
    /// The thread written by 50 members scrolled end to end then left,
    /// every avatar in initials: the witness of `photos`.
    Initials,
    /// The same thread, each member with a picture of 256 px (T114).
    Photos,
    /// Text selected over a thread of texts (T233, F560).
    Selection,
}

/// Draws of the window, stamped.
#[derive(Default)]
pub(crate) struct Probe {
    paints: Cell<u64>,
    stamps: RefCell<Vec<Instant>>,
    /// Beginning of the current draw, then how long each one took, in ms:
    /// from the render of the views to the end of their painting.
    begun: Cell<Option<Instant>>,
    draws: RefCell<Vec<f64>>,
}

/// The shell, and a mark painted at each draw.
struct Measured {
    shell: Entity<Shell>,
    probe: Rc<Probe>,
}

impl Render for Measured {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let probe = Rc::clone(&self.probe);
        probe.begun.set(Some(Instant::now()));
        div().size_full().child(self.shell.clone()).child(
            canvas(
                |_, _, _| {},
                move |_, _, _, _| {
                    probe.paints.set(probe.paints.get() + 1);
                    probe.stamps.borrow_mut().push(Instant::now());
                    if let Some(begun) = probe.begun.take() {
                        let took = begun.elapsed().as_secs_f64() * 1000.0;
                        probe.draws.borrow_mut().push(took);
                    }
                },
            )
            .absolute()
            .size_0(),
        )
    }
}

/// Resident memory of this process, read by `ps` every 10 ms on a
/// thread of its own; keeps the peak.
#[derive(Clone)]
pub(crate) struct Memory {
    now: Arc<AtomicU64>,
    peak: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

impl Memory {
    fn start() -> Self {
        let memory = Self {
            now: Arc::new(AtomicU64::new(resident_kb())),
            peak: Arc::new(AtomicU64::new(0)),
            stop: Arc::new(AtomicBool::new(false)),
        };
        let sampler = memory.clone();
        std::thread::spawn(move || {
            while !sampler.stop.load(Ordering::Relaxed) {
                let kb = resident_kb();
                sampler.now.store(kb, Ordering::Relaxed);
                sampler.peak.fetch_max(kb, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        memory
    }

    /// Resident memory now, in MB.
    pub(crate) fn now(&self) -> f64 {
        mb(self.now.load(Ordering::Relaxed))
    }

    /// Peak since the last reset, in MB.
    pub(crate) fn peak(&self) -> f64 {
        mb(self.peak.load(Ordering::Relaxed))
    }

    pub(crate) fn reset_peak(&self) {
        self.peak
            .store(self.now.load(Ordering::Relaxed), Ordering::Relaxed);
    }
}

fn mb(kb: u64) -> f64 {
    kb as f64 / 1024.0
}

fn resident_kb() -> u64 {
    let pid = std::process::id().to_string();
    Command::new("ps")
        .args(["-o", "rss", "-p", &pid])
        .output()
        .ok()
        .and_then(|out| {
            // A header line, then the figure in kB.
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            text.lines().last()?.trim().parse().ok()
        })
        .unwrap_or(0)
}

/// Runs `scenario` in its own window, writes the figures to `out`, then
/// quits.
pub(crate) fn run(scenario: Scenario, out: PathBuf) -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let case = match scenario {
        Scenario::Witness => MeasureCase::Witness,
        Scenario::Thread | Scenario::Viewer => MeasureCase::Pictures,
        Scenario::Gif => MeasureCase::Gif,
        Scenario::Initials => MeasureCase::Initials,
        Scenario::Photos => MeasureCase::Photos,
        Scenario::Selection => MeasureCase::Texts,
    };
    record_to(&out)?;
    let launched = {
        let _inside = runtime.enter();
        launch_measure(case)
    };
    let Some(handle) = launched else {
        tracing::error!(launched = false);
        return Ok(());
    };
    let memory = Memory::start();
    let app = Application::new().with_assets(icons::Assets);
    app.run(move |cx| open(cx, handle, memory, scenario));
    runtime.shutdown_background();
    Ok(())
}

/// The figures, logs of this module, go to `out`, and nothing else.
fn record_to(out: &Path) -> anyhow::Result<()> {
    let file = std::fs::File::create(out)?;
    let layer = tracing_subscriber::fmt::layer()
        .with_writer(Mutex::new(file))
        .with_ansi(false)
        .with_target(false)
        .with_level(false)
        .with_timer(tracing_subscriber::fmt::time::uptime())
        .with_filter(filter_fn(|metadata| {
            metadata.target().starts_with(module_path!())
        }));
    tracing_subscriber::registry().with(layer).init();
    Ok(())
}

/// Opens the measuring window, without the keyboard, then runs the
/// scenario in it.
fn open(cx: &mut App, handle: AppHandle, memory: Memory, scenario: Scenario) {
    fonts::load(cx);
    theme::install(Arc::clone(&handle.views().borrow().theme), cx);
    let options = window_options(cx);
    let (intents, views) = (handle.sender(), handle.views());
    let probe = Rc::new(Probe::default());
    let shown = Rc::clone(&probe);
    let opened = cx.open_window(options, move |window, cx| {
        let shell = cx.new(|cx| Shell::new(handle, out_log(), window, cx));
        cx.new(|_| Measured {
            shell,
            probe: shown,
        })
    });
    let parts = opened.and_then(|window| {
        window.update(cx, |measured, _, cx| {
            let root = measured.shell.read(cx).root();
            let text = root.read(cx).measured_text();
            (window, root.entity_id(), root.read(cx).measured(), text)
        })
    });
    let Ok((window, root, parts, text)) = parts else {
        cx.quit();
        return;
    };
    let run = scenarios::Run {
        window: window.into(),
        root,
        probe,
        memory,
        intents,
        views,
        parts,
        text,
    };
    cx.spawn(async move |cx| {
        run.scenario(scenario, cx).await;
        let _ = cx.update(|cx| cx.quit());
    })
    .detach();
    // Never left open: a scenario that does not end in time quits.
    cx.spawn(async move |cx| {
        cx.background_executor().timer(SCENARIO_LIMIT).await;
        tracing::info!(timed_out = true, limit_s = SCENARIO_LIMIT.as_secs());
        let _ = cx.update(|cx| cx.quit());
    })
    .detach();
}

/// The measuring window, which never takes the keyboard. macOS stops
/// drawing a window that others cover: the scenario then stalls until
/// `SCENARIO_LIMIT`, and the window must stay visible. Never a floating
/// panel: one took the keyboard in the third series.
fn window_options(cx: &App) -> WindowOptions {
    let theme = theme::current(cx);
    let (corner, (width, height)) = (WINDOW_CORNER, WINDOW_SIZE);
    let bounds = Bounds::new(point(px(corner), px(corner)), size(px(width), px(height)));
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: views::window_controls::titlebar(&theme),
        focus: false,
        ..WindowOptions::default()
    }
}

/// Log file of the shell, never written in this mode.
fn out_log() -> PathBuf {
    std::env::temp_dir().join("disvoice-measure.log")
}
