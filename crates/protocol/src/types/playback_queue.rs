//! A queue of music or of videos (F519), and the changes by which it travels:
//! whole for whoever arrives, then by differences, a few entries at a time.
//! Each change alone leaves the queue right: there is nothing to put together.

use serde::{Deserialize, Serialize};

use crate::constants::{MAX_PLAYBACK_QUEUE, PLAYBACK_PAGE_SIZE};
use crate::error::ValidationError;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::lists::{BoundedList, ListRule, unique_by};
use crate::types::playback::{PlaybackEntry, PlaybackEntryId};

/// Rule of [`PlaybackQueue`]: at most 199 entries, each once.
#[derive(Debug)]
pub enum PlaybackQueueRule {}
impl ListRule for PlaybackQueueRule {
    type Item = PlaybackEntry;
    const FIELD: &'static str = "entries";
    const MIN: usize = 0;
    const MAX: usize = MAX_PLAYBACK_QUEUE - 1;
    fn check(items: &[PlaybackEntry]) -> Result<(), ValidationError> {
        unique_by(items, |entry| entry.entry_id, Self::FIELD)
    }
}

/// Entries that wait, in the order they will play: the current one is not
/// among them (F519). It never travels whole in one message.
pub type PlaybackQueue = BoundedList<PlaybackQueueRule>;

/// Rule of [`PlaybackPage`]: at most 50 entries, each once.
#[derive(Debug)]
pub enum PlaybackPageRule {}
impl ListRule for PlaybackPageRule {
    type Item = PlaybackEntry;
    const FIELD: &'static str = "entries";
    const MIN: usize = 0;
    const MAX: usize = PLAYBACK_PAGE_SIZE;
    fn check(items: &[PlaybackEntry]) -> Result<(), ValidationError> {
        unique_by(items, |entry| entry.entry_id, Self::FIELD)
    }
}

/// Entries of one message, in the order they will play.
pub type PlaybackPage = BoundedList<PlaybackPageRule>;

/// Rule of [`RemovedEntries`]: 1 to 50 identifiers, each once.
#[derive(Debug)]
pub enum RemovedEntriesRule {}
impl ListRule for RemovedEntriesRule {
    type Item = PlaybackEntryId;
    const FIELD: &'static str = "entry_ids";
    const MIN: usize = 1;
    const MAX: usize = PLAYBACK_PAGE_SIZE;
    fn check(items: &[PlaybackEntryId]) -> Result<(), ValidationError> {
        unique_by(items, |id| *id, Self::FIELD)
    }
}

/// Entries that left a queue.
pub type RemovedEntries = BoundedList<RemovedEntriesRule>;

/// Change of a queue, carried by `playback_queue_changed`. In JSON, tagged by
/// `kind`: `{"kind":"replaced","entries":[…]}`,
/// `{"kind":"added","entries":[…]}`, `{"kind":"removed","entry_ids":[…]}` or
/// `{"kind":"moved","entry_id":8,"before":7}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlaybackQueueChange {
    /// The queue starts again from these entries; none: nothing waits. The
    /// rest of a longer queue follows, `added`.
    Replaced {
        /// Its first entries.
        entries: PlaybackPage,
    },
    /// Entries wait at the end.
    Added {
        /// Those entries.
        entries: PlaybackPage,
    },
    /// Entries wait no more: they left, or one became the current one.
    Removed {
        /// Which ones.
        entry_ids: RemovedEntries,
    },
    /// An entry waits elsewhere.
    Moved {
        /// Which one.
        entry_id: PlaybackEntryId,
        /// The one it now plays right before; `null`: it is the last one. The
        /// field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        before: Option<PlaybackEntryId>,
    },
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

impl PlaybackQueue {
    /// The messages that say this queue whole, to give in this order to
    /// someone who knows nothing of it: `replaced`, then `added`.
    pub fn told_whole(&self) -> Vec<PlaybackQueueChange> {
        let mut pages = self.as_slice().chunks(PLAYBACK_PAGE_SIZE).map(page);
        let first = PlaybackQueueChange::Replaced {
            entries: pages.next().unwrap_or_default(),
        };
        let others = pages.map(|entries| PlaybackQueueChange::Added { entries });
        std::iter::once(first).chain(others).collect()
    }

    /// The queue once this change is made. One that makes no sense here, about
    /// an entry that is not in the queue or that already is, changes nothing.
    #[must_use]
    pub fn changed(self, change: PlaybackQueueChange) -> Self {
        let mut items = self.into_inner();
        match change {
            PlaybackQueueChange::Replaced { entries } => items = entries.into_inner(),
            PlaybackQueueChange::Added { entries } => add(&mut items, entries),
            PlaybackQueueChange::Removed { entry_ids } => {
                items.retain(|entry| !entry_ids.as_slice().contains(&entry.entry_id));
            }
            PlaybackQueueChange::Moved { entry_id, before } => {
                move_to(&mut items, entry_id, before)
            }
            PlaybackQueueChange::Unknown => {}
        }
        Self::new(items).expect("no change goes past the bounds, nor repeats an entry")
    }

    /// The queue as someone who follows it by the messages alone knows it once
    /// told this change; `None`: it was never told, and a difference with it
    /// says nothing, or something unknown happened to it.
    pub fn followed(known: Option<Self>, change: PlaybackQueueChange) -> Option<Self> {
        let known = match change {
            PlaybackQueueChange::Replaced { .. } => Some(Self::default()),
            PlaybackQueueChange::Added { .. }
            | PlaybackQueueChange::Removed { .. }
            | PlaybackQueueChange::Moved { .. } => known,
            PlaybackQueueChange::Unknown => None,
        };
        known.map(|known| known.changed(change))
    }
}

/// A part of a queue, which has no duplicate either.
fn page(entries: &[PlaybackEntry]) -> PlaybackPage {
    PlaybackPage::new(entries.to_vec()).expect("a part no longer than a page")
}

/// Adds at the end those that are not there, until the queue is full.
fn add(items: &mut Vec<PlaybackEntry>, entries: PlaybackPage) {
    for entry in entries.into_inner() {
        if items.len() < PlaybackQueueRule::MAX && place_of(items, entry.entry_id).is_none() {
            items.push(entry);
        }
    }
}

fn move_to(
    items: &mut Vec<PlaybackEntry>,
    entry_id: PlaybackEntryId,
    before: Option<PlaybackEntryId>,
) {
    let Some(from) = place_of(items, entry_id) else {
        return;
    };
    let to = match before {
        // Before itself: it stays there.
        Some(before) if before == entry_id => return,
        Some(before) => match place_of(items, before) {
            // Its own place becomes free before it.
            Some(place) if from < place => place - 1,
            Some(place) => place,
            None => return,
        },
        None => items.len() - 1,
    };
    let entry = items.remove(from);
    items.insert(to, entry);
}

fn place_of(items: &[PlaybackEntry], id: PlaybackEntryId) -> Option<usize> {
    items.iter().position(|entry| entry.entry_id == id)
}

/// Rule of [`PlaybackCount`]: 1 to 200.
#[derive(Debug)]
pub enum PlaybackCountRule {}
impl RangeRule for PlaybackCountRule {
    const FIELD: &'static str = "count";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_PLAYBACK_QUEUE as u64;
}

/// Number of entries added to a queue or removed from it.
pub type PlaybackCount = BoundedInt<PlaybackCountRule>;

impl PlaybackCount {
    /// A single entry.
    pub const ONE: Self = Self::constant(1);
}

/// Rule of [`QueuePlace`]: 0 to 199.
#[derive(Debug)]
pub enum QueuePlaceRule {}
impl RangeRule for QueuePlaceRule {
    const FIELD: &'static str = "position";
    const MIN: u64 = 0;
    const MAX: u64 = MAX_PLAYBACK_QUEUE as u64 - 1;
}

/// Place of a new entry (F519): 0, it is the current one; 1, the next one.
pub type QueuePlace = BoundedInt<QueuePlaceRule>;
