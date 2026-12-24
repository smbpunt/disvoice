//! What a slow viewer receives (F487), pure logic: a ladder of steps, from
//! everything asked to webcams cut. First the webcams go light (last one
//! first), then the shares, then webcams are cut (last one first).

use std::time::{Duration, Instant};

use crate::signal::{Stream, ViewRequest};

/// Cost of a video with its headers and some retransmissions, in kbit/s.
pub(super) fn cost_kbps(stream: Stream) -> u32 {
    match (stream.webcam, stream.light) {
        (true, false) => 1_600,
        (true, true) => 330,
        (false, false) => 6_300,
        (false, true) => 850,
    }
}

/// Share of the estimate that the videos may use.
const MARGIN_PERCENT: u32 = 90;
/// Time during which a step up must stay affordable.
const RAISE_AFTER: Duration = Duration::from_secs(2);

/// Position of a viewer on its ladder.
#[derive(Debug, Default)]
pub(super) struct Fit {
    level: usize,
    affordable_since: Option<Instant>,
}

/// What is served for each asked view; `None`: cut.
pub(super) type Served = Vec<Option<Stream>>;

/// The view as asked, after `level` steps down.
fn apply(views: &[ViewRequest], level: usize) -> Served {
    let mut served: Served = views.iter().map(|view| Some(view.stream)).collect();
    let light = |webcam: bool| {
        (0..views.len())
            .rev()
            .filter(move |index| views[*index].stream.webcam == webcam)
            .filter(|index| !views[*index].stream.light)
            .map(|index| (index, false))
    };
    let cuts = (0..views.len())
        .rev()
        .filter(|index| views[*index].stream.webcam)
        .map(|index| (index, true));
    for (index, cut) in light(true).chain(light(false)).chain(cuts).take(level) {
        served[index] = (!cut).then_some(Stream {
            light: true,
            ..views[index].stream
        });
    }
    served
}

fn steps(views: &[ViewRequest]) -> usize {
    let full = views.iter().filter(|view| !view.stream.light).count();
    full + views.iter().filter(|view| view.stream.webcam).count()
}

fn total(served: &Served) -> u32 {
    served.iter().flatten().copied().map(cost_kbps).sum()
}

impl Fit {
    /// Versions to serve at `now` with this estimate.
    pub(super) fn choose(
        &mut self,
        views: &[ViewRequest],
        estimate_kbps: Option<u32>,
        now: Instant,
    ) -> Served {
        let last = steps(views);
        self.level = self.level.min(last);
        let Some(estimate) = estimate_kbps else {
            return apply(views, self.level);
        };
        let budget = estimate / 100 * MARGIN_PERCENT;
        let target = (0..=last)
            .find(|level| total(&apply(views, *level)) <= budget)
            .unwrap_or(last);
        if target >= self.level {
            self.level = target;
            self.affordable_since = None;
        } else {
            let since = *self.affordable_since.get_or_insert(now);
            if now.saturating_duration_since(since) >= RAISE_AFTER {
                self.level = target;
                self.affordable_since = None;
            }
        }
        apply(views, self.level)
    }

    /// Everything asked, and what the next step up needs, in kbit/s.
    pub(super) fn wishes(&self, views: &[ViewRequest]) -> (u32, u32) {
        let next = total(&apply(views, self.level.saturating_sub(1)));
        (next, total(&apply(views, 0)))
    }

    /// Is a step up waiting for its delay?
    pub(super) fn is_waiting(&self) -> bool {
        self.affordable_since.is_some()
    }
}
