//! A row of the queue dragged to another place (F562). The row under the
//! pointer shows on which side the dragged one would go; near an end of the
//! list, and beyond, the list scrolls by itself: the last one of a long queue
//! becomes the first in one gesture. Entries are named, never ranks: the queue
//! may change meanwhile.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_client_core::app::{
    DropSide, PlaybackEntryId, QueueId, QueueItemView, QueueView, queue_drop_side, scroll_speed,
};
use gpui::{
    App, AppContext as _, Context, Div, DragMoveEvent, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, Stateful, StatefulInteractiveElement as _, Styled,
    UniformListScrollHandle, Window, point, px,
};

use crate::intents::Intents;
use crate::theme::{self, Theme};
use crate::views::widgets::{Pointer, card_surface, one_line};

/// Longest time counted between two frames of a list that scrolls: a late frame
/// does not make it leap.
const LONGEST_FRAME: Duration = Duration::from_millis(50);

/// Row being dragged, and what is drawn under the pointer: its title. Over the
/// player it goes under it, like all that this window draws (F533).
#[derive(Clone)]
pub(super) struct DraggedRow {
    entry: PlaybackEntryId,
    title: String,
}

impl Render for DraggedRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        card_surface(&t)
            .max_w(t.size.members_column)
            .px(t.space.md)
            .py(t.space.sm)
            .rounded(t.radius.md)
            .font_family(t.font.ui)
            .text_size(t.text.sm)
            .text_color(t.color.text)
            .child(one_line(self.title.clone()))
    }
}

/// `row`, that of `item` among `items`, can be dragged, and receives the others.
/// `lit`: a row held beyond the end of the list would go on this side.
pub(super) fn movable(
    row: Stateful<Div>,
    (id, item, items): (QueueId, &QueueItemView, &Arc<[QueueItemView]>),
    lit: Option<DropSide>,
    (intents, theme): (&Intents, &Theme),
) -> Stateful<Div> {
    let onto = item.entry;
    let dragged = DraggedRow {
        entry: onto,
        title: item.playing.title.clone(),
    };
    let (items, intents, theme) = (Arc::clone(items), intents.clone(), theme.clone());
    line(row, lit, &theme)
        .cursor_grab()
        .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
        .drag_over::<DraggedRow>(move |style, dragged, _, _| {
            line(style, queue_drop_side(&items, dragged.entry, onto), &theme)
        })
        .on_drop(move |dragged: &DraggedRow, _, _| {
            intents.send(id.dropped(dragged.entry, onto));
        })
}

/// Lights the side of a row where the dragged one would go. The other side
/// gives its room up: the text stays put.
fn line<S: Styled>(row: S, side: Option<DropSide>, t: &Theme) -> S {
    let row = match side {
        Some(DropSide::Before) => row.border_b(Pixels::ZERO),
        Some(DropSide::After) => row
            .border_t(Pixels::ZERO)
            .pt(t.space.xs + t.size.border_thick),
        None => return row,
    };
    row.border_color(t.color.accent)
}

/// A row let go in the column but on no other goes to the end of the queue it
/// is beyond.
pub(super) fn dropped_beyond(
    scroll: &QueueScroll,
    queue: &QueueView,
    intents: &Intents,
) -> impl Fn(&DraggedRow, &mut Window, &mut App) + 'static {
    let (scroll, intents) = (scroll.clone(), intents.clone());
    let (id, items) = (queue.id, Arc::clone(&queue.items));
    move |dragged, _, _| {
        if let Some(onto) = scroll.end(&items) {
            intents.send(id.dropped(dragged.entry, onto));
        }
    }
}

/// End of the queue the pointer is beyond.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    First,
    Last,
}

/// Scroll of the list of a queue, kept between two draws.
#[derive(Clone, Default)]
pub(crate) struct QueueScroll(Rc<Scroll>);

#[derive(Default)]
struct Scroll {
    list: UniformListScrollHandle,
    /// The queue it is that of.
    shown: Cell<Option<QueueId>>,
    /// Height of the pointer during the gesture.
    pointer: Cell<Pixels>,
    /// The row held beyond an end, in the column: which one, and which end.
    beyond: Cell<Option<(PlaybackEntryId, End)>>,
    /// The pointer over the rows, for their titles (F567).
    pointer_on_rows: Pointer,
    /// Last frame of the list scrolling by itself.
    scrolled_at: Cell<Option<Instant>>,
}

impl QueueScroll {
    /// That of this queue: another one starts from its top.
    pub(super) fn of(&self, id: QueueId) -> &UniformListScrollHandle {
        if self.0.shown.replace(Some(id)) != Some(id) {
            let list = self.0.list.0.borrow();
            list.base_handle
                .set_offset(point(Pixels::ZERO, Pixels::ZERO));
        }
        &self.0.list
    }

    /// The pointer, as the titles of the rows follow it.
    pub(super) fn pointer(&self) -> &Pointer {
        &self.0.pointer_on_rows
    }

    /// The pointer moved with a row, anywhere in the window.
    pub(super) fn follow(&self, event: &DragMoveEvent<DraggedRow>, window: &mut Window, cx: &App) {
        let at = event.event.position;
        self.0.pointer.set(at.y);
        let end = self.beyond(at.y).filter(|_| event.bounds.contains(&at));
        let entry = event.drag(cx).entry;
        self.0.beyond.set(end.map(|end| (entry, end)));
        if self.0.scrolled_at.get().is_none() && self.speed(cx) != 0. {
            self.0.scrolled_at.set(Some(Instant::now()));
            self.next_frame(window);
        }
    }

    /// The end that a pointer at this height is beyond: over the rows, or under
    /// the last one.
    fn beyond(&self, y: Pixels) -> Option<End> {
        let list = self.0.list.0.borrow();
        let bounds = list.base_handle.bounds();
        let rows = list
            .last_item_size
            .map_or(Pixels::ZERO, |size| size.contents.height);
        let last = (bounds.top() + list.base_handle.offset().y + rows).min(bounds.bottom());
        if y < bounds.top() {
            Some(End::First)
        } else {
            (y > last).then_some(End::Last)
        }
    }

    /// The row of `items` that is this end.
    fn end(&self, items: &[QueueItemView]) -> Option<PlaybackEntryId> {
        let (_, end) = self.0.beyond.get()?;
        let row = match end {
            End::First => items.first(),
            End::Last => items.last(),
        };
        row.map(|item| item.entry)
    }

    /// The row to light while another is held beyond it, and its side.
    pub(super) fn lit(
        &self,
        items: &[QueueItemView],
        cx: &App,
    ) -> Option<(PlaybackEntryId, DropSide)> {
        if !cx.has_active_drag() {
            self.0.beyond.set(None);
        }
        let (dragged, _) = self.0.beyond.get()?;
        let onto = self.end(items)?;
        queue_drop_side(items, dragged, onto).map(|side| (onto, side))
    }

    /// Goes on by itself: the pointer may stay where it is.
    fn next_frame(&self, window: &mut Window) {
        let scroll = self.clone();
        window.on_next_frame(move |window, cx| {
            let now = Instant::now();
            let since = scroll.0.scrolled_at.take().unwrap_or(now);
            let speed = scroll.speed(cx);
            if speed == 0. {
                return;
            }
            let elapsed = now.duration_since(since).min(LONGEST_FRAME);
            if scroll.by(px(speed * elapsed.as_secs_f32())) {
                scroll.0.scrolled_at.set(Some(now));
                window.refresh();
                scroll.next_frame(window);
            }
        });
    }

    /// Nothing once the row is let go, nor away from both ends.
    fn speed(&self, cx: &App) -> f32 {
        if !cx.has_active_drag() {
            return 0.;
        }
        let list = self.0.list.0.borrow().base_handle.bounds();
        let edge = theme::current(cx).space.x5l.min(list.size.height / 4.);
        let (top, bottom) = (list.top() + edge, list.bottom() - edge);
        scroll_speed(self.0.pointer.get().into(), top.into(), bottom.into())
    }

    /// Scrolls by `step`, downwards if positive; `false` at the end.
    fn by(&self, step: Pixels) -> bool {
        let list = self.0.list.0.borrow();
        let handle = &list.base_handle;
        let from = handle.offset();
        let to = (from.y - step)
            .max(-handle.max_offset().height)
            .min(Pixels::ZERO);
        handle.set_offset(point(from.x, to));
        to != from.y
    }
}
