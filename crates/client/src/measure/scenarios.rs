//! The measured scenarios, step by step. Their figures go out as logs
//! of this module, which the measuring mode writes to its file.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_client_core::app::{
    AppView, FilesIntent, Intent, MEASURED_SERVER, MainView, PictureId, PictureIntent,
};
use gpui::{AnyWindowHandle, AsyncApp, Entity, EntityId, ListOffset, ListState, Pixels, px};
use tokio::sync::{mpsc, watch};
use tracing::info;

use super::{Memory, Probe, Scenario};
use crate::views::attachments::{NearPictures, Part, PictureCache, key};

/// Pixels scrolled per step.
const STEP: f32 = 60.0;
/// Opening of the viewer, repeated.
const OPENINGS: usize = 20;

/// A moment of a scenario, named in the figures.
#[derive(Debug, Clone, Copy)]
enum Moment {
    Start,
    ThreadShown,
    ThreadLeft1s,
    ThreadLeft3s,
    ViewerClosed,
    GifStill,
    GifLeft1s,
    End,
}

pub(super) struct Run {
    pub(super) window: AnyWindowHandle,
    /// The application view, notified as a scroll of the thread does.
    pub(super) root: EntityId,
    pub(super) probe: Rc<Probe>,
    pub(super) memory: Memory,
    pub(super) intents: mpsc::UnboundedSender<Intent>,
    pub(super) views: watch::Receiver<Arc<AppView>>,
    pub(super) parts: (ListState, Entity<PictureCache>, NearPictures),
}

fn percentile(values: &[f64], rank: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    match sorted.len() {
        0 => f64::NAN,
        len => sorted[((rank / 100.0) * (len - 1) as f64).round() as usize],
    }
}

impl Run {
    pub(super) async fn scenario(mut self, scenario: Scenario, cx: &mut AsyncApp) {
        info!(?scenario, load = %load());
        let start = self.settle(cx).await;
        match scenario {
            Scenario::Witness | Scenario::Thread | Scenario::Initials | Scenario::Photos => {
                self.thread(scenario, start, cx).await;
            }
            Scenario::Viewer => self.viewer(cx).await,
            Scenario::Gif => self.gif(cx).await,
        }
        self.activity(cx, Moment::End).await;
    }

    fn mem(&self, moment: Moment) -> f64 {
        let now = self.memory.now();
        info!(?moment, rss_mb = format_args!("{now:.1}"));
        now
    }

    async fn sleep(cx: &AsyncApp, ms: u64) {
        cx.background_executor()
            .timer(Duration::from_millis(ms))
            .await;
    }

    /// Waits for `count` more draws, at most 500 ms.
    async fn frames(&self, cx: &AsyncApp, count: u64) {
        let target = self.probe.paints.get() + count;
        let begun = Instant::now();
        while self.probe.paints.get() < target && begun.elapsed() < Duration::from_millis(500) {
            Self::sleep(cx, 1).await;
        }
    }

    /// Redraws the application view.
    fn redraw(&self, cx: &mut AsyncApp) {
        let _ = cx.update(|cx| cx.notify(self.root));
    }

    fn send(&self, intent: Intent) {
        let _ = self.intents.send(intent);
    }

    async fn settle(&mut self, cx: &mut AsyncApp) -> f64 {
        self.frames(cx, 3).await;
        Self::sleep(cx, 3000).await;
        self.activity(cx, Moment::Start).await;
        let start = self.mem(Moment::Start);
        self.memory.reset_peak();
        start
    }

    /// Is the window or the application active, and which application
    /// is in front.
    async fn activity(&mut self, cx: &mut AsyncApp, moment: Moment) {
        let active = self
            .window
            .update(cx, |_, window, _| window.is_window_active())
            .unwrap_or(false);
        let front = cx.background_executor().spawn(async { front_app() }).await;
        info!(?moment, window_active = active, front_app = %front);
    }

    fn ready(&self, cx: &mut AsyncApp, part: Part, file: &PictureId) -> bool {
        let cache = self.parts.1.clone();
        cx.update(|cx| {
            cache.update(cx, |cache, _| {
                cache.is_ready(&key(part, MEASURED_SERVER, file))
            })
        })
        .unwrap_or(false)
    }

    /// Waits until `part` of `file` is ready in the cache, at most
    /// `ms`; how long it took.
    async fn until_ready(
        &self,
        cx: &mut AsyncApp,
        part: Part,
        file: &PictureId,
        ms: u64,
    ) -> Option<f64> {
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_millis(ms) {
            if self.ready(cx, part, file) {
                return Some(begun.elapsed().as_secs_f64() * 1000.0);
            }
            self.redraw(cx);
            Self::sleep(cx, 5).await;
        }
        None
    }

    /// Opens the thread; the file of its newest message and the intent
    /// that opens it in the viewer.
    async fn open_thread(&mut self, cx: &mut AsyncApp) -> Option<(PictureId, Intent)> {
        self.send(Intent::SelectServer(MEASURED_SERVER));
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(10) {
            if let Some(last) = newest(&self.views.borrow()) {
                self.frames(cx, 2).await;
                Self::sleep(cx, 300).await;
                return Some(last);
            }
            Self::sleep(cx, 10).await;
        }
        info!(thread_shown = false);
        None
    }

    async fn thread(&mut self, scenario: Scenario, start: f64, cx: &mut AsyncApp) {
        if self.open_thread(cx).await.is_none() {
            return;
        }
        self.mem(Moment::ThreadShown);
        self.activity(cx, Moment::ThreadShown).await;
        let (gaps, steps, seen) = self.scroll(cx).await;
        let peak = self.memory.peak();
        let p95 = percentile(&gaps, 95.0);
        info!(
            steps,
            pictures_drawn = seen,
            gaps = gaps.len(),
            p50_ms = format_args!("{:.2}", percentile(&gaps, 50.0)),
            p95_ms = format_args!("{p95:.2}"),
            max_ms = format_args!("{:.2}", percentile(&gaps, 100.0)),
            p95_held = p95 < 16.7,
        );
        info!(
            peak_mb = format_args!("{peak:.1}"),
            peak_above_start_mb = format_args!("{:+.1}", peak - start),
        );
        Self::sleep(cx, 700).await;
        self.redraw(cx);
        self.frames(cx, 2).await;
        match scenario {
            Scenario::Thread => self.missing(cx),
            Scenario::Photos => self.missing_photos(cx),
            Scenario::Witness | Scenario::Initials | Scenario::Viewer | Scenario::Gif => {}
        }
        let held = self.parts.1.clone();
        let cached = cx.update(|cx| held.read(cx).len()).unwrap_or(0);
        info!(cached_at_stop = cached);
        self.send(Intent::OpenHome);
        self.frames(cx, 3).await;
        Self::sleep(cx, 1000).await;
        let after_1s = self.mem(Moment::ThreadLeft1s);
        Self::sleep(cx, 2000).await;
        let after_3s = self.mem(Moment::ThreadLeft3s);
        let cached = cx.update(|cx| held.read(cx).len()).unwrap_or(0);
        info!(
            back_1s_mb = format_args!("{:+.1}", after_1s - start),
            back_3s_mb = format_args!("{:+.1}", after_3s - start),
            back_held = after_3s - start < 20.0,
            cached_after = cached,
        );
    }

    /// Jumps to the top of the thread, then scrolls down by code, 60 px
    /// per draw, to its end. The offset is carried item by item with
    /// their measured heights: `scroll_by` would leap over the items GPUI
    /// has not measured yet. The gaps between draws, the steps, and how
    /// many pictures were drawn.
    async fn scroll(&mut self, cx: &mut AsyncApp) -> (Vec<f64>, u32, usize) {
        let list = self.parts.0.clone();
        let (mut item, mut offset) = (0, 0.0_f32);
        list.scroll_to(ListOffset {
            item_ix: 0,
            offset_in_item: Pixels::ZERO,
        });
        self.redraw(cx);
        self.frames(cx, 2).await;
        Self::sleep(cx, 300).await;
        let from = self.probe.stamps.borrow().len();
        let mut seen = std::collections::HashSet::new();
        let (mut steps, mut still, mut last) = (0, 0, None);
        while item < list.item_count() && steps < 3000 && still < 3 {
            offset += STEP;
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
            self.redraw(cx);
            self.frames(cx, 1).await;
            seen.extend(self.parts.2.drawn());
            steps += 1;
            // At the end, GPUI holds the top where it is.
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
        (gaps, steps, seen.len())
    }

    /// Every picture the last draw placed must be ready in the cache.
    fn missing(&mut self, cx: &mut AsyncApp) {
        let drawn = self.parts.2.drawn();
        let missing = drawn
            .iter()
            .filter(|file| !self.ready(cx, Part::Thumbnail, file))
            .count();
        info!(
            missing_at_stop = missing,
            drawn_at_stop = drawn.len(),
            none_missing = missing == 0 && !drawn.is_empty(),
        );
    }

    async fn viewer(&mut self, cx: &mut AsyncApp) {
        let Some((file, open)) = self.open_thread(cx).await else {
            return;
        };
        if self
            .until_ready(cx, Part::Thumbnail, &file, 5000)
            .await
            .is_none()
        {
            info!(thumbnail_ready = false);
        }
        Self::sleep(cx, 1000).await;
        self.mem(Moment::ViewerClosed);
        let mut after = Vec::new();
        for opening in 1..=OPENINGS {
            self.send(open.clone());
            let shown = self.until_ready(cx, Part::Whole, &file, 5000).await;
            self.frames(cx, 2).await;
            self.send(Intent::Files(FilesIntent::Pictures(PictureIntent::Close)));
            self.frames(cx, 3).await;
            Self::sleep(cx, 300).await;
            let now = self.memory.now();
            info!(
                opening,
                shown_ms = ?shown.map(f64::round),
                closed_rss_mb = format_args!("{now:.1}"),
            );
            after.push(now);
        }
        if let (Some(second), Some(last)) = (after.get(1), after.last()) {
            let growth = last - second;
            info!(
                second_rss_mb = format_args!("{second:.1}"),
                last_rss_mb = format_args!("{last:.1}"),
                growth_mb = format_args!("{growth:+.1}"),
                growth_held = growth < 5.0,
                peak_mb = format_args!("{:.1}", self.memory.peak()),
            );
        }
    }

    async fn gif(&mut self, cx: &mut AsyncApp) {
        let Some((file, _)) = self.open_thread(cx).await else {
            return;
        };
        let Some(gif) = file.file() else {
            return;
        };
        let _ = self.until_ready(cx, Part::Thumbnail, &file, 5000).await;
        Self::sleep(cx, 1000).await;
        let before = self.mem(Moment::GifStill);
        self.memory.reset_peak();
        let from = self.probe.stamps.borrow().len();
        self.send(hover(PictureIntent::Hover(gif)));
        let playing = self.until_ready(cx, Part::Animation, &file, 5000).await;
        Self::sleep(cx, 3000).await;
        let draws = self.probe.stamps.borrow().len() - from;
        let peak = self.memory.peak();
        info!(
            first_frame_ms = ?playing.map(f64::round),
            draws_in_3s = draws,
            peak_mb = format_args!("{peak:.1}"),
            peak_above_still_mb = format_args!("{:+.1}", peak - before),
        );
        self.send(hover(PictureIntent::Unhover(gif)));
        self.frames(cx, 3).await;
        Self::sleep(cx, 1000).await;
        let after = self.mem(Moment::GifLeft1s);
        let playing = self.ready(cx, Part::Animation, &file);
        info!(
            back_mb = format_args!("{:+.1}", after - before),
            still_playing = playing,
        );
    }
}

fn hover(intent: PictureIntent) -> Intent {
    Intent::Files(FilesIntent::Pictures(intent))
}

/// File of the newest message of the displayed thread and the intent
/// that opens it.
fn newest(view: &AppView) -> Option<(PictureId, Intent)> {
    let MainView::Server(server) = &view.main else {
        return None;
    };
    let chat = server.chat()?;
    if chat.messages.len() < 2 {
        return None;
    }
    let picture = chat.messages.last()?.attachments.pictures.first()?;
    Some((picture.picture.clone(), picture.open.clone()))
}

/// Load averages of the machine.
pub(super) fn load() -> String {
    std::process::Command::new("sysctl")
        .args(["-n", "vm.loadavg"])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// Name of the application in front, read with `lsappinfo`.
fn front_app() -> String {
    let run = |args: &[&str]| {
        std::process::Command::new("lsappinfo")
            .args(args)
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .unwrap_or_default()
    };
    let front = run(&["front"]);
    // `"Firefox" ASN:… (in front)` then other lines: the quoted name.
    let info = run(&["info", "-only", "name", &front]);
    info.split('"').nth(1).unwrap_or_default().to_owned()
}
