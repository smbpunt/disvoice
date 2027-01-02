//! What changed among the entries that wait in a queue, since it was last told
//! (F519): the members follow the queue by these differences, and are sent the
//! whole of it only when they arrive or ask for it. Pure logic.

use disvoice_protocol::{
    PLAYBACK_PAGE_SIZE, PlaybackEntry, PlaybackEntryId, PlaybackPage, PlaybackQueueChange,
    RemovedEntries,
};

/// One difference, whatever its size.
#[derive(Debug, PartialEq, Eq)]
enum Change {
    /// The queue starts, or is over: nothing waits.
    Emptied,
    /// These wait at the end.
    Added(Vec<PlaybackEntry>),
    /// These wait no more.
    Removed(Vec<PlaybackEntryId>),
    /// This one waits right before `before`, or at the end.
    Moved {
        entry_id: PlaybackEntryId,
        before: Option<PlaybackEntryId>,
    },
}

/// Differences to tell, in their order: whoever knew the queue before the
/// first one knows it after the last.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Changes(Vec<Change>);

impl Changes {
    /// The queue starts, or is over: what happened to it before no longer
    /// matters.
    pub(super) fn emptied(&mut self) {
        self.0 = vec![Change::Emptied];
    }

    /// This entry waits at the end.
    pub(super) fn added(&mut self, entry: PlaybackEntry) {
        self.push(Change::Added(vec![entry]));
    }

    /// This entry waits no more.
    pub(super) fn removed(&mut self, entry: PlaybackEntryId) {
        self.push(Change::Removed(vec![entry]));
    }

    /// This entry waits right before `before`, or at the end.
    pub(super) fn moved(&mut self, entry_id: PlaybackEntryId, before: Option<PlaybackEntryId>) {
        self.push(Change::Moved { entry_id, before });
    }

    /// Those of `next` come after.
    pub(super) fn extend(&mut self, next: Self) {
        for change in next.0 {
            self.push(change);
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Two in a row of the same kind make one: a playlist, or a queue that is
    /// cleared, takes a few messages and not one for each entry.
    fn push(&mut self, change: Change) {
        match (self.0.last_mut(), change) {
            (Some(Change::Added(before)), Change::Added(entries)) => before.extend(entries),
            (Some(Change::Removed(before)), Change::Removed(entries)) => before.extend(entries),
            (_, change) => self.0.push(change),
        }
    }

    /// As they travel, a page at most in each message.
    pub(super) fn told(self) -> Vec<PlaybackQueueChange> {
        self.0.into_iter().flat_map(told).collect()
    }
}

fn told(change: Change) -> Vec<PlaybackQueueChange> {
    match change {
        Change::Emptied => vec![PlaybackQueueChange::Replaced {
            entries: PlaybackPage::default(),
        }],
        Change::Added(entries) => {
            let pages = entries.chunks(PLAYBACK_PAGE_SIZE).map(|page| {
                // An identifier is given to one entry only.
                let entries = PlaybackPage::new(page.to_vec()).expect("a page of new entries");
                PlaybackQueueChange::Added { entries }
            });
            pages.collect()
        }
        Change::Removed(entries) => {
            let pages = entries.chunks(PLAYBACK_PAGE_SIZE).map(|page| {
                // An entry leaves once.
                let entry_ids = RemovedEntries::new(page.to_vec()).expect("a page of entries gone");
                PlaybackQueueChange::Removed { entry_ids }
            });
            pages.collect()
        }
        Change::Moved { entry_id, before } => vec![PlaybackQueueChange::Moved { entry_id, before }],
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{Nickname, PlaybackRequester, PreviewTitle, UserId, VideoId};

    use super::*;

    fn id(value: u64) -> PlaybackEntryId {
        PlaybackEntryId::new(value).unwrap()
    }

    fn entry(value: u64) -> PlaybackEntry {
        PlaybackEntry {
            entry_id: id(value),
            video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
            title: PreviewTitle::new("Un titre").unwrap(),
            requester: PlaybackRequester {
                user_id: UserId::new(1).unwrap(),
                nickname: Nickname::new("alice").unwrap(),
            },
            duration_ms: None,
        }
    }

    /// Kind and numbers of a change.
    fn numbers(change: &PlaybackQueueChange) -> (&'static str, Vec<u64>) {
        let of = |entries: &PlaybackPage| {
            let entries = entries.as_slice().iter();
            entries.map(|entry| entry.entry_id.get()).collect()
        };
        match change {
            PlaybackQueueChange::Replaced { entries } => ("replaced", of(entries)),
            PlaybackQueueChange::Added { entries } => ("added", of(entries)),
            PlaybackQueueChange::Removed { entry_ids } => {
                let ids = entry_ids.as_slice().iter();
                ("removed", ids.map(|id| id.get()).collect())
            }
            PlaybackQueueChange::Moved { entry_id, .. } => ("moved", vec![entry_id.get()]),
            PlaybackQueueChange::Unknown => ("unknown", Vec::new()),
        }
    }

    fn told(changes: Changes) -> Vec<(&'static str, Vec<u64>)> {
        changes.told().iter().map(numbers).collect()
    }

    /// F519: in order; those that follow one another with the same kind travel
    /// together, fifty at most.
    #[test]
    fn changes_travel_in_order_by_pages() {
        let mut changes = Changes::default();
        (1..=99).for_each(|n| changes.added(entry(n)));
        changes.moved(id(99), Some(id(1)));
        changes.moved(id(98), None);
        let mut next = Changes::default();
        next.removed(id(1));
        next.removed(id(2));
        next.moved(id(97), None);
        changes.extend(next);
        changes.removed(id(3));
        changes.added(entry(100));
        let expected = [
            ("added", (1..=50).collect()),
            ("added", (51..=99).collect()),
            ("moved", vec![99]),
            ("moved", vec![98]),
            ("removed", vec![1, 2]),
            ("moved", vec![97]),
            ("removed", vec![3]),
            ("added", vec![100]),
        ];
        assert_eq!(told(changes), expected);
        assert!(Changes::default().is_empty());
        assert_eq!(told(Changes::default()), []);
    }

    /// A queue that is over forgets what happened to it before; what follows
    /// is that of the next one.
    #[test]
    fn a_queue_that_is_over_starts_again_from_nothing() {
        let mut changes = Changes::default();
        changes.added(entry(1));
        changes.removed(id(1));
        changes.emptied();
        changes.emptied();
        changes.added(entry(2));
        let expected = [("replaced", vec![]), ("added", vec![2])];
        assert_eq!(told(changes), expected);
    }
}
