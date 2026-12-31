//! A row of the queue dragged to another place (F562). The row under the
//! pointer shows on which side the dragged one would go; near an end of the
//! list, and beyond, the list scrolls by itself: the last one of a long queue
//! becomes the first in one gesture. Entries are named, never ranks: the queue
//! may change meanwhile.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::app::{
    DropSide, PlaybackEntryId, QueueId, QueueItemView, QueueView, queue_drop_side,
};
use gpui::{
    App, Div, DragMoveEvent, Pixels, Stateful, Styled, UniformListScrollHandle, Window, point,
};

use crate::intents::Intents;
use crate::theme::Theme;
use crate::views::moves::{Dragged, dragged_by, receives};
use crate::views::widgets::{EdgeScroll, Pointer};

/// Row being dragged, its title under the pointer. Over the player it goes
/// under it, like all that this window draws (F533).
pub(super) type DraggedRow = Dragged<PlaybackEntryId>;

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
        name: item.playing.title.clone().into(),
    };
    let row = dragged_by(line(row, lit, theme), dragged, |_| {});
    let (items, theme) = (Arc::clone(items), theme.clone());
    receives(
        row,
        move |style, dragged: &DraggedRow| {
            line(style, queue_drop_side(&items, dragged.entry, onto), &theme)
        },
        move |dragged| id.dropped(dragged.entry, onto),
        intents,
    )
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

struct Scroll {
    list: UniformListScrollHandle,
    /// The queue it is that of.
    shown: Cell<Option<QueueId>>,
    /// The row held beyond an end, in the column: which one, and which end.
    beyond: Cell<Option<(PlaybackEntryId, End)>>,
    /// The pointer over the rows, for their titles (F567).
    pointer_on_rows: Pointer,
    /// The list scrolls by itself during the gesture.
    edge: EdgeScroll,
}

impl Default for Scroll {
    fn default() -> Self {
        let list = UniformListScrollHandle::default();
        let edge = EdgeScroll::of(list.0.borrow().base_handle.clone());
        Self {
            list,
            shown: Cell::default(),
            beyond: Cell::default(),
            pointer_on_rows: Pointer::default(),
            edge,
        }
    }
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
        let end = self.beyond(at.y).filter(|_| event.bounds.contains(&at));
        let entry = event.drag(cx).entry;
        self.0.beyond.set(end.map(|end| (entry, end)));
        self.0.edge.follow(at.y, window, cx);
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
}
