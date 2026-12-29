//! Place of the thread told to the model (F35, F214): at the bottom or
//! above, only as measured on the list as it is drawn.

use std::cell::Cell;

use disvoice_client_core::app::{Intent, Reading, ScrollReport};
use gpui::{ListState, px};

use crate::intents::Intents;

/// Distance to the bottom of the thread, in points, under which a new message
/// scrolls it and the thread counts as at the bottom (F35).
const FOLLOW_MARGIN: f32 = 48.;

/// What the list told the model: the last requested scroll
/// it applied, the last reported place, and what is needed to know whether
/// the measured place matches the drawn list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Reported {
    pub(super) applied: Option<u64>,
    pub(super) sent: Option<Reading>,
    /// Number of the list, changed on every reset, replacement
    /// of items or set scroll: its items are only measured at the
    /// next draw.
    pub(super) generation: u64,
    /// Number of the list at the last draw.
    pub(super) drawn: u64,
}

/// What triggers a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Trigger {
    /// Scroll by the user.
    User,
    /// Frame following the draw of the list with this number, after a reset
    /// or a set scroll.
    Frame(u64),
}

/// Is the thread at the bottom, within the margin?
pub(super) fn near_bottom(state: &ListState) -> bool {
    let max = state.max_offset_for_scrollbar().height;
    let offset = state.scroll_px_offset_for_scrollbar().y;
    max + offset <= px(FOLLOW_MARGIN)
}

/// Reports to the model the measured place of the thread (F35, F214).
pub(super) fn report(
    list: &ListState,
    known: &Cell<Reported>,
    intents: &Intents,
    trigger: Trigger,
) {
    let now = if near_bottom(list) {
        Reading::Bottom
    } else {
        Reading::Above
    };
    let reported = known.get();
    if let Some(report) = decide(now, reported, trigger) {
        known.set(Reported {
            sent: Some(now),
            ..reported
        });
        intents.send(Intent::ThreadScrolled(report));
    }
}

/// Report to send for place `now`: always on the frame following the
/// draw of a reset or a set scroll, otherwise only if
/// it changes; never before the first requested scroll, to which it
/// is tied. The place is only read on a list drawn as it
/// is: if it changed since (items not yet measured), nothing
/// goes out, the next draw will report it.
pub(super) fn decide(now: Reading, reported: Reported, trigger: Trigger) -> Option<ScrollReport> {
    let serial = reported.applied?;
    let send = match trigger {
        Trigger::Frame(drawn) => drawn == reported.generation,
        Trigger::User => reported.drawn == reported.generation && reported.sent != Some(now),
    };
    send.then_some(ScrollReport {
        serial,
        reading: now,
    })
}
