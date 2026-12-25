//! Reading top of the thread when its items change (F32, F35): what
//! is being read does not move, except for a message arriving before the eyes.

use std::sync::Arc;

use disvoice_client_core::app::MessageView;
use gpui::Pixels;

/// Reading top of the list: an item, and the offset in that
/// item.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Top {
    pub(super) item: usize,
    pub(super) offset: Pixels,
}

/// Reading top after the change `changed` of a list going from
/// `old_count` to `new_count` items: the bottom if a message arrived
/// before the eyes (`arrived`), otherwise [`top_after`].
pub(super) fn next_top(
    before: Top,
    old_count: usize,
    new_count: usize,
    changed: &Changed,
    arrived: bool,
) -> Option<Top> {
    if arrived {
        return Some(Top {
            item: new_count,
            offset: Pixels::ZERO,
        });
    }
    top_after(before, old_count, changed)
}

/// Reading top to set after the replacement of messages `changed`
/// (the history row, item 0, keeps its place); `None` if the
/// list was following the bottom (`top` after the last of the `old_count`
/// items): it continues on its own.
pub(super) fn top_after(top: Top, old_count: usize, changed: &Changed) -> Option<Top> {
    if top.item >= old_count {
        return None;
    }
    let (start, old_end, new_end) = (1 + changed.start, 1 + changed.old_end, 1 + changed.new_end);
    let first = Top {
        item: new_end,
        offset: Pixels::ZERO,
    };
    let older_page = changed.start == 0 && changed.old_end == 0 && changed.new_end > 0;
    Some(match top.item {
        // On the history row: the older page arrives
        // above the message being read, which stays at the top.
        0 if older_page => first,
        item if item < start => top,
        item if item >= old_end => Top {
            item: item + new_end - old_end,
            ..top
        },
        // In the replaced range: the same item if it still exists,
        // otherwise the next one.
        item if item < new_end => top,
        _ => first,
    })
}

/// Changed part between two message sequences: `old[start..old_end]`
/// became `new[start..new_end]`, the common start and end being
/// kept.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Changed {
    pub(super) start: usize,
    pub(super) old_end: usize,
    pub(super) new_end: usize,
}

impl Changed {
    pub(super) fn is_empty(&self) -> bool {
        self.start == self.old_end && self.start == self.new_end
    }
}

/// The same slice, given again by the model when nothing may have changed
/// it, is not compared.
pub(super) fn changed(old: &Arc<[MessageView]>, new: &Arc<[MessageView]>) -> Changed {
    if Arc::ptr_eq(old, new) {
        return Changed {
            start: new.len(),
            old_end: new.len(),
            new_end: new.len(),
        };
    }
    let start = old
        .iter()
        .zip(new.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let tail = old[start..]
        .iter()
        .rev()
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    Changed {
        start,
        old_end: old.len() - tail,
        new_end: new.len() - tail,
    }
}
