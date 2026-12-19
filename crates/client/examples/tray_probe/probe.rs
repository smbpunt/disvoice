//! The GPUI side of the probe: one window, then measures (a) to (d) in an
//! order that keeps the window shown as little as possible.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Application, AsyncApp, Bounds, Context, IntoElement, ParentElement, Render,
    Styled, Window, WindowBounds, WindowHandle, WindowOptions, div, px, rgb, size,
};

use crate::sys::{self, Badge, NativeWindow, Tray};

/// Icon changes of measure (a).
const ICON_CHANGES: usize = 100;
/// Close and reopen cycles of measure (b).
const CYCLES: usize = 20;
/// Length of measure (c), window hidden.
const IDLE: Duration = Duration::from_secs(60);
/// Longest wait for the window to hide or show again.
const WAIT_LIMIT: Duration = Duration::from_secs(2);
/// Dock or taskbar badges of measure (d): a count, the cap, a dot
/// (mentions without count), nothing.
const BADGES: [Option<&str>; 4] = [Some("3"), Some("99+"), Some("•"), None];

/// Counts the frames GPUI draws, to see when the window is drawn again
/// and whether it is drawn while hidden.
struct Probe {
    frames: Rc<Cell<u64>>,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.frames.set(self.frames.get() + 1);
        div()
            .size_full()
            .bg(rgb(0x1e1f22))
            .text_color(rgb(0xdbdee1))
            .p_4()
            .child("tray_probe (T116): measuring, do not touch")
    }
}

pub fn main() {
    if std::env::args().any(|arg| arg == "--login-item") {
        sys::login_item();
        return;
    }
    let app = Application::new();
    // The Dock click on macOS (window hidden) runs the same code as the
    // icon click: a single way to reopen.
    app.on_reopen(reopen);
    app.run(|cx: &mut App| {
        let frames = Rc::new(Cell::new(0));
        let bounds = Bounds::centered(None, size(px(480.), px(240.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..WindowOptions::default()
        };
        let counter = frames.clone();
        let opened = cx.open_window(options, |_, cx| cx.new(|_| Probe { frames: counter }));
        let handle = match opened {
            Ok(handle) => handle,
            Err(error) => {
                eprintln!("cannot open the window: {error}");
                cx.quit();
                return;
            }
        };
        cx.spawn(async move |cx| {
            if let Err(error) = measure(handle, frames, cx).await {
                eprintln!("measure stopped: {error}");
            }
            cx.update(|cx| cx.quit()).ok();
        })
        .detach();
    });
}

/// The code the icon click (and the Dock click) will run: application
/// brought forward, every hidden window shown again where it was.
fn reopen(cx: &mut App) {
    cx.activate(true);
    for window in cx.windows() {
        window
            .update(cx, |_, window, _| {
                if let Some(native) = NativeWindow::of(window) {
                    native.reopen();
                }
            })
            .ok();
    }
}

async fn measure(
    handle: WindowHandle<Probe>,
    frames: Rc<Cell<u64>>,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let native = handle
        .update(cx, |_, window, _| NativeWindow::of(window))
        .map_err(|error| error.to_string())?
        .ok_or("no native window")?;
    // The cross hides instead of closing; hidden on the next turn of the
    // main loop, outside GPUI's borrow of the application.
    let hidden = native.clone();
    handle
        .update(cx, |_, window, cx| {
            window.on_window_should_close(cx, move |_, cx| {
                let hidden = hidden.clone();
                cx.spawn(async move |_| hidden.hide()).detach();
                false
            });
        })
        .map_err(|error| error.to_string())?;
    pause(cx, Duration::from_millis(500)).await;

    let tray = measure_icon(cx).await;
    measure_badge(&native, cx).await;
    measure_cycles(&handle, &native, &frames, cx).await?;
    measure_idle(&native, &frames, cx).await;
    if let Some(tray) = tray {
        tray.remove();
    }
    println!("end: window {}", shown_label(native.is_shown()));
    Ok(())
}

/// (a) Icon created, its image changed 100 times.
async fn measure_icon(cx: &mut AsyncApp) -> Option<Tray> {
    let start = Instant::now();
    let Some(mut tray) = Tray::create() else {
        println!("(a) icon: creation failed");
        return None;
    };
    let created = start.elapsed();
    let start = Instant::now();
    let menu = tray.build_menu();
    let menu_time = start.elapsed();
    let mut times = Vec::with_capacity(ICON_CHANGES);
    let mut failures = 0;
    for change in 0..ICON_CHANGES {
        let start = Instant::now();
        if !tray.set_state(change % 4) {
            failures += 1;
        }
        times.push(start.elapsed());
        // One change per turn of the main loop, as voice state changes come.
        pause(cx, Duration::from_millis(10)).await;
    }
    println!(
        "(a) icon: created in {}, menu of 8 items built in {} ({}), {ICON_CHANGES} image changes: {}, failures {failures}, visible: {}",
        ms(created),
        ms(menu_time),
        if menu { "ok" } else { "failed" },
        stats(&mut times),
        tray.is_visible(),
    );
    Some(tray)
}

/// (d) Badge written then read back, four states.
async fn measure_badge(native: &NativeWindow, cx: &mut AsyncApp) {
    let Some(badge) = Badge::new(native) else {
        println!("(d) badge: unavailable");
        return;
    };
    for label in BADGES {
        let start = Instant::now();
        let written = badge.set(label);
        let time = start.elapsed();
        let read = match badge.read() {
            Some(read) => {
                let same = read.as_deref() == label;
                format!(
                    "read {read:?} ({})",
                    if same { "same" } else { "DIFFERENT" }
                )
            }
            None => "no read back on this system".to_owned(),
        };
        println!(
            "(d) badge {label:?}: written {} in {}, {read}",
            if written { "ok" } else { "FAILED" },
            ms(time),
        );
        pause(cx, Duration::from_millis(300)).await;
    }
}

/// (b) Window closed by the cross path, hidden, reopened by the click
/// path: durations, frame and screen, 20 times.
async fn measure_cycles(
    handle: &WindowHandle<Probe>,
    native: &NativeWindow,
    frames: &Rc<Cell<u64>>,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let mut hide_times = Vec::with_capacity(CYCLES);
    let mut show_times = Vec::with_capacity(CYCLES);
    let mut same_place = 0;
    let mut alive = 0;
    for cycle in 1..=CYCLES {
        let before = native.placement();
        let start = Instant::now();
        native.request_close();
        let hidden = wait_until(cx, || !native.is_shown()).await;
        hide_times.push(start.elapsed());
        if handle.update(cx, |_, _, _| ()).is_ok() {
            alive += 1;
        }
        pause(cx, Duration::from_millis(150)).await;

        let drawn = frames.get();
        let start = Instant::now();
        cx.update(reopen).map_err(|error| error.to_string())?;
        handle
            .update(cx, |_, window, _| window.refresh())
            .map_err(|error| error.to_string())?;
        let shown = wait_until(cx, || native.is_shown() && frames.get() > drawn).await;
        show_times.push(start.elapsed());
        let after = native.placement();
        if before == after {
            same_place += 1;
        } else {
            println!("(b) cycle {cycle}: before {before:?}, after {after:?}");
        }
        if !hidden || !shown {
            println!("(b) cycle {cycle}: hidden {hidden}, shown again {shown}");
        }
        pause(cx, Duration::from_millis(150)).await;
    }
    println!(
        "(b) {CYCLES} cycles: hide {}, reopen to first frame {}, same frame and screen {same_place}/{CYCLES}, window still open {alive}/{CYCLES}",
        stats(&mut hide_times),
        stats(&mut show_times),
    );
    println!("(b) frame and screen: {:?}", native.placement());
    Ok(())
}

/// (c) Process alive, window hidden: core share over 60 s.
async fn measure_idle(native: &NativeWindow, frames: &Rc<Cell<u64>>, cx: &mut AsyncApp) {
    native.request_close();
    wait_until(cx, || !native.is_shown()).await;
    pause(cx, Duration::from_millis(500)).await;
    let drawn = frames.get();
    let cpu = sys::cpu_time();
    let start = Instant::now();
    pause(cx, IDLE).await;
    let wall = start.elapsed();
    let used = sys::cpu_time().saturating_sub(cpu);
    println!(
        "(c) hidden {:.1} s: CPU {} ms, {:.3} % of a core, frames drawn while hidden {}",
        wall.as_secs_f64(),
        used.as_millis(),
        100.0 * used.as_secs_f64() / wall.as_secs_f64(),
        frames.get() - drawn,
    );
}

async fn pause(cx: &AsyncApp, duration: Duration) {
    cx.background_executor().timer(duration).await;
}

/// Polls `done` every millisecond; false if it is still not true after
/// [`WAIT_LIMIT`].
async fn wait_until(cx: &AsyncApp, done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > WAIT_LIMIT {
            return false;
        }
        pause(cx, Duration::from_millis(1)).await;
    }
    true
}

fn shown_label(shown: bool) -> &'static str {
    if shown { "shown" } else { "hidden" }
}

fn ms(duration: Duration) -> String {
    format!("{:.3} ms", duration.as_secs_f64() * 1000.0)
}

/// p50, p99 and maximum.
fn stats(times: &mut [Duration]) -> String {
    times.sort();
    let at = |share: f64| {
        let rank = (share * times.len() as f64).ceil() as usize;
        times[rank.clamp(1, times.len()) - 1]
    };
    match times.last() {
        Some(max) => format!(
            "p50 {}, p99 {}, max {}",
            ms(at(0.5)),
            ms(at(0.99)),
            ms(*max)
        ),
        None => "no sample".to_owned(),
    }
}
