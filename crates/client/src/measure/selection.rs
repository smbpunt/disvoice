//! Text selected over the thread (T233, F560), with the fonts of the system
//! and the real drawing: the pointer is that of the scenario, given to the
//! selection by code. No event is sent, to the system nor to the window: what
//! routes the clicks is not measured here. The window is drawn by code too, so
//! that it can stay behind the others: a draw is timed from the render of the
//! views to the end of their painting, without the GPU nor the screen.

use std::time::{Duration, Instant};

use disvoice_client_core::app::{AppView, Intent, MEASURED_SERVER, MainView};
use gpui::{AsyncApp, Bounds, ListOffset, Pixels, Point, point, px, size};
use tracing::info;

use super::machine::load;
use super::scenarios::{Run, percentile};

/// Moves of the pointer over the thread.
const MOVES: usize = 600;
/// Longest wait for the thread to scroll to an end.
const SCROLL_LIMIT: Duration = Duration::from_secs(20);
/// Sizes the window takes during a gesture, then its first one again.
const SIZES: [(f32, f32); 6] = [
    (700., 860.),
    (1200., 600.),
    (900., 500.),
    (1100., 900.),
    (650., 640.),
    (900., 860.),
];

impl Run {
    pub(super) async fn selection(&mut self, cx: &mut AsyncApp) {
        self.send(Intent::SelectServer(MEASURED_SERVER));
        let begun = Instant::now();
        while messages(&self.views.borrow()) < 2 && begun.elapsed() < Duration::from_secs(10) {
            Self::sleep(cx, 10).await;
        }
        for _ in 0..5 {
            self.draw(cx);
            Self::sleep(cx, 100).await;
        }
        info!(messages = messages(&self.views.borrow()), viewport = ?self.viewport());
        self.heights(cx).await;
        self.moves(cx).await;
        self.beyond_the_edges(cx).await;
        self.resized(cx).await;
        info!(load = %load());
    }

    fn viewport(&self) -> Bounds<Pixels> {
        self.text.1.viewport()
    }

    /// Point of the thread, from its left and its top.
    fn at(&self, across: f32, down: f32) -> Point<Pixels> {
        let room = self.viewport();
        let x = room.left() + room.size.width * across;
        point(x, room.top() + room.size.height * down)
    }

    async fn moved(&self, cx: &mut AsyncApp, at: Point<Pixels>) {
        self.text.0.drag(at, &self.text.1);
        self.draw(cx);
        // The engine and the other tasks have their turn.
        Self::sleep(cx, 1).await;
    }

    /// Draws the window now, the application view included.
    fn draw(&self, cx: &mut AsyncApp) {
        let root = self.root;
        let _ = self.window.update(cx, |_, window, cx| {
            cx.notify(root);
            window.draw(cx).clear();
        });
    }

    /// Height of each message on screen.
    fn shown(&self) -> Vec<(usize, Pixels)> {
        let list = &self.parts.0;
        (0..list.item_count())
            .filter_map(|item| Some((item, list.bounds_for_item(item)?.size.height)))
            .collect()
    }

    async fn heights(&self, cx: &mut AsyncApp) {
        // At rest at its bottom, the list tells the bounds of no message.
        let list = &self.parts.0;
        list.scroll_to(ListOffset {
            item_ix: list.item_count() / 2,
            offset_in_item: Pixels::ZERO,
        });
        self.draw(cx);
        let before = self.shown();
        self.text.0.press(self.at(0.1, 0.0), 1);
        for step in 1..=20 {
            self.moved(cx, self.at(0.9, step as f32 / 20.)).await;
        }
        let after = self.shown();
        let copied = self.text.0.copied().map_or(0, |text| text.len());
        self.text.0.release(self.at(0.9, 1.0));
        info!(
            measured = before.len(),
            copied_bytes = copied,
            heights_same = before == after && !before.is_empty() && copied > 0,
        );
    }

    /// The pointer goes up and down the thread; the same draws without a
    /// selection first, as a witness.
    async fn moves(&self, cx: &mut AsyncApp) {
        for selecting in [false, true] {
            if selecting {
                self.text.0.press(self.at(0.3, 0.02), 1);
            } else {
                self.text.0.press(self.at(0.3, 0.02), 1);
                self.text.0.release(self.at(0.3, 0.02));
            }
            let from = self.probe.draws.borrow().len();
            for step in 0..MOVES {
                let turn = step as f32 / 60.;
                let down = 0.5 - 0.48 * turn.cos();
                self.moved(cx, self.at(0.5 + 0.4 * (turn * 7.).sin(), down))
                    .await;
            }
            let copied = self.text.0.copied().map_or(0, |text| text.len());
            self.text.0.release(self.at(0.5, 0.5));
            let draws = self.probe.draws.borrow()[from..].to_vec();
            info!(
                selecting,
                copied_bytes = copied,
                draws = draws.len(),
                draw_p50_ms = format_args!("{:.2}", percentile(&draws, 50.0)),
                draw_p95_ms = format_args!("{:.2}", percentile(&draws, 95.0)),
                draw_max_ms = format_args!("{:.2}", percentile(&draws, 100.0)),
                p95_held = percentile(&draws, 95.0) <= 16.0,
                load = %load(),
            );
        }
    }

    /// The pointer stays above the thread, then under it: the thread scrolls
    /// to its end by itself, and the selection grows with it.
    async fn beyond_the_edges(&self, cx: &mut AsyncApp) {
        let list = self.parts.0.clone();
        for (edge, down) in [("top", -0.15), ("bottom", 1.15)] {
            self.text.0.press(self.at(0.5, 0.5), 1);
            let from = self.probe.draws.borrow().len();
            let begun = Instant::now();
            self.moved(cx, self.at(0.5, down)).await;
            let start = self.text.0.copied().map_or(0, |text| text.len());
            let (mut last, mut still) = (None, 0);
            while still < 20 && begun.elapsed() < SCROLL_LIMIT {
                Self::sleep(cx, 8).await;
                // What the window does itself between two frames on screen.
                self.text.0.frame(&self.text.1, Instant::now());
                self.draw(cx);
                let top = list.logical_scroll_top();
                let at = Some((top.item_ix, top.offset_in_item));
                still = if at == last { still + 1 } else { 0 };
                last = at;
            }
            let copied = self.text.0.copied().map_or(0, |text| text.len());
            self.text.0.release(self.at(0.5, down));
            let draws = self.probe.draws.borrow()[from..].to_vec();
            info!(
                edge,
                took_s = format_args!("{:.1}", begun.elapsed().as_secs_f64()),
                scroll_top = ?last,
                items = list.item_count(),
                bytes_at_first = start,
                bytes_at_last = copied,
                draws = draws.len(),
                draw_p95_ms = format_args!("{:.2}", percentile(&draws, 95.0)),
            );
        }
    }

    /// The window changes size while the button is down.
    async fn resized(&self, cx: &mut AsyncApp) {
        self.text.0.press(self.at(0.2, 0.2), 1);
        for (width, height) in SIZES {
            let _ = self.window.update(cx, |_, window, _| {
                window.resize(size(px(width), px(height)));
            });
            for step in 0..10 {
                self.moved(cx, self.at(0.8, 0.1 * step as f32)).await;
            }
            let copied = self.text.0.copied().map_or(0, |text| text.len());
            info!(width, height, viewport = ?self.viewport().size, copied_bytes = copied);
        }
        self.text.0.release(self.at(0.8, 0.9));
    }
}

fn messages(view: &AppView) -> usize {
    let MainView::Server(server) = &view.main else {
        return 0;
    };
    server.chat().map_or(0, |chat| chat.messages.len())
}
