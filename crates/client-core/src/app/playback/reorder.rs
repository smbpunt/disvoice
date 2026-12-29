//! Order of a queue, changed by dragging a row (F562). Rows are named by their
//! entries, never by their ranks: the queue may change during the gesture.

use disvoice_protocol::{PlaybackEntry, PlaybackEntryId, PlaybackRequest};

/// Side of the row under the pointer where the dragged one goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropSide {
    /// Dragged up: right before it.
    Before,
    /// Dragged down: right after it.
    After,
}

/// Where `entry` goes, dropped on `onto`: it takes its place. `None` on itself,
/// or if either no longer waits in this queue.
pub(crate) fn drop_side(
    mut queue: impl Iterator<Item = PlaybackEntryId>,
    entry: PlaybackEntryId,
    onto: PlaybackEntryId,
) -> Option<DropSide> {
    let first = queue.find(|id| [entry, onto].contains(id))?;
    let (side, last) = if first == entry {
        (DropSide::After, onto)
    } else {
        (DropSide::Before, entry)
    };
    queue.any(|id| id == last).then_some(side)
}

/// The request of this drop; `None`: nothing moves.
pub(crate) fn moved(
    queue: &[PlaybackEntry],
    entry: PlaybackEntryId,
    onto: PlaybackEntryId,
) -> Option<PlaybackRequest> {
    let mut ids = queue.iter().map(|entry| entry.entry_id);
    let before = match drop_side(ids.clone(), entry, onto)? {
        DropSide::Before => Some(onto),
        DropSide::After => {
            ids.find(|id| *id == onto)?;
            ids.next()
        }
    };
    Some(PlaybackRequest::MovePlaybackEntry {
        entry_id: entry,
        before,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: u64) -> PlaybackEntryId {
        PlaybackEntryId::new(value).unwrap()
    }

    /// F562: up, it goes before the row it is dropped on, down, after it: both
    /// ends of the queue are reached.
    #[test]
    fn a_dropped_row_takes_the_place_of_the_other() {
        let side = |entry, onto| drop_side((1..=4).map(id), id(entry), id(onto));
        assert_eq!(side(4, 1), Some(DropSide::Before));
        assert_eq!(side(1, 4), Some(DropSide::After));
        assert_eq!(side(2, 2), None, "on itself");
        assert_eq!(side(9, 2), None, "gone");
        assert_eq!(side(2, 9), None, "on a gone one");
    }
}
