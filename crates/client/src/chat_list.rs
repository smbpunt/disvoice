//! Virtualized list of the message thread (approach chosen by T56): GPUI
//! only draws the visible messages and keeps the height of the others. This
//! module keeps the number of list items up to date with the messages
//! published by the model, has the changed ones remeasured, and keeps the
//! V1.4 thread behaviour: another channel opens at the bottom, an
//! arriving message scrolls only if we were at the bottom (F35),
//! a displayed message that changes (formatting toggle, edited
//! message, spoiler revealed) or an older or newer page
//! (F32) does not move what is being read. GPUI brings the reading top back to the
//! start of a replaced range: it is read before and set again after
//! ([`place::top_after`]).
//!
//! The scroll decided by the model (jump to a message, back to the bottom,
//! start of a newer page, F214) is applied once per number.
//! The list does not decide where the thread is: it reports to the model what
//! it measures, tied to the last applied scroll, after every
//! set scroll and when the user reaches the bottom or leaves it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::ServerId;
use disvoice_client_core::app::{
    AppView, ChannelId, HistoryView, Intent, MainView, MessageMenuIntent, MessageView, Reading,
    ScrollOrder, ScrollReport, ScrollTo,
};
use gpui::{ListAlignment, ListOffset, ListState, Pixels, Point, px};

use crate::intents::Intents;
use crate::views::message_actions::MenuAnchor;
use place::{Changed, Top, changed, next_top};

mod place;

/// Distance to the bottom of the thread, in points, under which a new message
/// scrolls it and the thread counts as at the bottom (F35).
const FOLLOW_MARGIN: f32 = 48.;

/// Height drawn beyond the visible part, in points: the neighbouring
/// messages are ready before they appear.
const OVERDRAW: f32 = 600.;

/// Displayed thread: server, channel, top and bottom rows, messages.
struct Shown {
    server: ServerId,
    channel: ChannelId,
    history: HistoryView,
    newer: HistoryView,
    messages: Arc<[MessageView]>,
    scroll: Option<ScrollOrder>,
}

/// What the list told the model: the last requested scroll
/// it applied, the last reported place, and what is needed to know whether
/// the measured place matches the drawn list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Reported {
    applied: Option<u64>,
    sent: Option<Reading>,
    /// Number of the list, changed on every reset, replacement
    /// of items or set scroll: its items are only measured at the
    /// next draw.
    generation: u64,
    /// Number of the list at the last draw.
    drawn: u64,
}

/// What triggers a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trigger {
    /// Scroll by the user.
    User,
    /// Frame following the draw of the list with this number, after a reset
    /// or a set scroll.
    Frame(u64),
}

/// What `follow` did to the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Nothing,
    /// Items replaced, reading top unchanged.
    Replaced,
    /// Items replaced and reading top set again.
    Moved,
}

/// List of the thread and what it shows. Item 0: the
/// history row; item `i + 1`: message `i`; last item: the
/// next-messages row (empty at the latest messages).
pub(crate) struct ChatList {
    state: ListState,
    shown: RefCell<Option<Shown>>,
    reported: Rc<Cell<Reported>>,
    intents: Intents,
    /// The list was just reset or scrolled without the user:
    /// its real place is reported after the next draw (a message
    /// near the bottom cannot go all the way up).
    recheck: Cell<bool>,
    /// Point where the open menu of a message is drawn (F226).
    menu: MenuAnchor,
    /// Scroll offset of the thread while a message has its menu open: the
    /// user moving the thread away from it closes the menu, which stays
    /// where it was opened (F226). `None` without an open menu.
    menu_at: Rc<Cell<Option<Point<Pixels>>>>,
}

impl ChatList {
    /// List that reports the place of the thread to the model, through `intents`.
    pub(crate) fn new(intents: Intents) -> Self {
        let state = ListState::new(0, ListAlignment::Bottom, px(OVERDRAW));
        let reported = Rc::new(Cell::new(Reported::default()));
        let menu_at = Rc::new(Cell::new(None));
        let (list, known, sender) = (state.clone(), Rc::clone(&reported), intents.clone());
        let at = Rc::clone(&menu_at);
        // Called during scrolling, list borrowed: the place is read
        // right after.
        state.set_scroll_handler(move |_, _, cx| {
            let (list, known, sender) = (list.clone(), Rc::clone(&known), sender.clone());
            let at = Rc::clone(&at);
            cx.defer(move |_| {
                close_menu_if_moved(&list, &at, &sender);
                report(&list, &known, &sender, Trigger::User);
            });
        });
        Self {
            state,
            shown: RefCell::default(),
            reported,
            intents,
            recheck: Cell::default(),
            menu: MenuAnchor::default(),
            menu_at,
        }
    }

    /// Called on every draw of the center panel: the list with this number is laid out in
    /// this frame. After a reset or a set scroll, reports
    /// the place of the thread on the next frame, without requesting one; nothing if
    /// the list changed in the meantime (it will be reported after its own
    /// draw).
    pub(crate) fn recheck_after_frame(&self, window: &gpui::Window) {
        let mut reported = self.reported.get();
        reported.drawn = reported.generation;
        self.reported.set(reported);
        if !self.recheck.take() {
            return;
        }
        let (list, known, sender) = (
            self.state.clone(),
            Rc::clone(&self.reported),
            self.intents.clone(),
        );
        let drawn = reported.drawn;
        window.on_next_frame(move |_, _| report(&list, &known, &sender, Trigger::Frame(drawn)));
    }

    /// The items or the reading top just changed: the measured
    /// place is no longer valid before the next draw.
    fn touch(&self) {
        let mut reported = self.reported.get();
        reported.generation += 1;
        self.reported.set(reported);
    }

    /// State of the list, given to the `list` element of the chat.
    pub(crate) fn state(&self) -> &ListState {
        &self.state
    }

    /// Point where the open menu of a message is drawn (F226).
    pub(crate) fn menu_anchor(&self) -> &MenuAnchor {
        &self.menu
    }

    /// Follows the screen published by the model.
    pub(crate) fn follow(&self, view: &AppView) {
        let next = shown(view);
        match (&*self.shown.borrow(), &next) {
            (Some(old), Some(new)) if (old.server, old.channel) == (new.server, new.channel) => {
                let change = self.update(old, new);
                if change != Change::Nothing {
                    self.touch();
                }
                if change == Change::Moved {
                    self.recheck.set(true);
                }
            }
            // Another channel (or back to the chat): the list restarts from the bottom.
            (_, Some(new)) => {
                self.state.reset(2 + new.messages.len());
                self.touch();
                self.recheck.set(true);
            }
            (_, None) => {}
        }
        if let Some(new) = &next {
            self.apply_order(new);
        }
        let menu_open = next
            .as_ref()
            .is_some_and(|new| new.messages.iter().any(MessageView::menu_open));
        self.menu_at
            .set(menu_open.then(|| self.state.scroll_px_offset_for_scrollbar()));
        self.shown.replace(next);
    }

    /// Scroll requested by the model, if it is new.
    fn apply_order(&self, new: &Shown) {
        let Some(order) = new.scroll else {
            return;
        };
        let mut reported = self.reported.get();
        let found = target(&new.messages, order, reported.applied);
        if reported.applied == Some(order.serial) {
            return;
        }
        reported.applied = Some(order.serial);
        reported.generation += 1;
        self.reported.set(reported);
        self.recheck.set(true);
        let item = match found {
            Some(Target::Bottom) => self.state.item_count(),
            Some(Target::Item(item)) => item,
            None => return,
        };
        self.state.scroll_to(ListOffset {
            item_ix: item,
            offset_in_item: Pixels::ZERO,
        });
    }

    /// Same channel: only the changed items are replaced, and the list
    /// follows an arrived message if we were at the bottom.
    fn update(&self, old: &Shown, new: &Shown) -> Change {
        let changed = changed(&old.messages, &new.messages);
        let history = old.history != new.history;
        let newer = old.newer != new.newer;
        if changed.is_empty() && !history && !newer {
            return Change::Nothing;
        }
        let near_bottom = near_bottom(&self.state);
        let old_count = self.state.item_count();
        let before = self.state.logical_scroll_top();
        // The bottom first: the message indices do not depend on it.
        if newer {
            let last = 1 + old.messages.len();
            self.state.splice(last..last + 1, 1);
        }
        if history {
            self.state.splice(0..1, 1);
        }
        if !changed.is_empty() {
            let Changed {
                start,
                old_end,
                new_end,
            } = changed;
            self.state.splice(1 + start..1 + old_end, new_end - start);
        }
        let last = |messages: &[MessageView]| messages.last().map(|message| message.id);
        // Only a message arrived at the latest messages makes the bottom followed;
        // a newer page (F214) is placed by the model.
        let live = old.newer == HistoryView::Complete && !newer;
        let arrived = live && near_bottom && last(&new.messages) != last(&old.messages);
        let before = Top {
            item: before.item_ix,
            offset: before.offset_in_item,
        };
        let count = self.state.item_count();
        let Some(Top { item, offset }) = next_top(before, old_count, count, &changed, arrived)
        else {
            return Change::Replaced;
        };
        self.state.scroll_to(ListOffset {
            item_ix: item,
            offset_in_item: offset,
        });
        Change::Moved
    }
}

/// Is the thread at the bottom, within the margin?
fn near_bottom(state: &ListState) -> bool {
    let max = state.max_offset_for_scrollbar().height;
    let offset = state.scroll_px_offset_for_scrollbar().y;
    max + offset <= px(FOLLOW_MARGIN)
}

/// A wheel event over the thread: the open menu closes if the thread really
/// moved. GPUI calls the scroll handler for every wheel event, those
/// without a delta included (end of a trackpad gesture).
fn close_menu_if_moved(list: &ListState, menu_at: &Cell<Option<Point<Pixels>>>, intents: &Intents) {
    if let Some(at) = menu_at.get()
        && list.scroll_px_offset_for_scrollbar() != at
    {
        menu_at.set(None);
        intents.send(Intent::MessageMenu(MessageMenuIntent::Close));
    }
}

/// Reports to the model the measured place of the thread (F35, F214).
fn report(list: &ListState, known: &Cell<Reported>, intents: &Intents, trigger: Trigger) {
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
fn decide(now: Reading, reported: Reported, trigger: Trigger) -> Option<ScrollReport> {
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

/// Chat thread displayed, if there is one.
fn shown(view: &AppView) -> Option<Shown> {
    let MainView::Server(server) = &view.main else {
        return None;
    };
    let chat = server.chat()?;
    Some(Shown {
        server: server.id,
        channel: chat.id,
        history: chat.history,
        newer: chat.newer,
        messages: Arc::clone(&chat.messages),
        scroll: chat.scroll,
    })
}

/// Where a requested scroll leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Bottom,
    /// Item of the list: the message, at the top of the visible area.
    Item(usize),
}

/// Scroll to apply for `order`, if it has not already been applied
/// (`applied`) and if its message is displayed.
fn target(messages: &[MessageView], order: ScrollOrder, applied: Option<u64>) -> Option<Target> {
    if applied == Some(order.serial) {
        return None;
    }
    match order.to {
        ScrollTo::Bottom => Some(Target::Bottom),
        ScrollTo::Message(id) => messages
            .iter()
            .position(|message| message.id == id)
            .map(|index| Target::Item(1 + index)),
    }
}

#[cfg(test)]
mod tests;
