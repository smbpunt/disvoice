//! A queue told by differences (F519): bounds, shapes, and the same queue on
//! both sides whatever happens to it.

use super::*;
use crate::types::tests_v14::{entry, entry_json};

fn id(value: u64) -> PlaybackEntryId {
    PlaybackEntryId::new(value).unwrap()
}

fn page(values: impl IntoIterator<Item = u64>) -> PlaybackPage {
    PlaybackPage::new(values.into_iter().map(entry).collect()).unwrap()
}

fn queue(values: impl IntoIterator<Item = u64>) -> PlaybackQueue {
    PlaybackQueue::new(values.into_iter().map(entry).collect()).unwrap()
}

fn ids(queue: &PlaybackQueue) -> Vec<u64> {
    let entries = queue.as_slice().iter();
    entries.map(|entry| entry.entry_id.get()).collect()
}

fn added(values: impl IntoIterator<Item = u64>) -> PlaybackQueueChange {
    let entries = page(values);
    PlaybackQueueChange::Added { entries }
}

fn removed(values: &[u64]) -> PlaybackQueueChange {
    let entry_ids = RemovedEntries::new(values.iter().copied().map(id).collect()).unwrap();
    PlaybackQueueChange::Removed { entry_ids }
}

fn moved(entry: u64, before: Option<u64>) -> PlaybackQueueChange {
    PlaybackQueueChange::Moved {
        entry_id: id(entry),
        before: before.map(id),
    }
}

#[test]
fn changes_have_these_shapes() {
    let entries = page([8, 9]);
    let written = json!([entry_json(8), entry_json(9)]);
    for (change, frame) in [
        (
            PlaybackQueueChange::Replaced { entries },
            json!({"kind": "replaced", "entries": written}),
        ),
        (added([8, 9]), json!({"kind": "added", "entries": written})),
        (
            removed(&[8, 9]),
            json!({"kind": "removed", "entry_ids": [8, 9]}),
        ),
        (
            moved(8, Some(7)),
            json!({"kind": "moved", "entry_id": 8, "before": 7}),
        ),
        (
            moved(8, None),
            json!({"kind": "moved", "entry_id": 8, "before": null}),
        ),
    ] {
        assert_json(change, frame.clone());
        for field in frame.as_object().unwrap().keys() {
            let absent = without(&frame, field);
            assert!(!accepts::<PlaybackQueueChange>(absent), "{field}");
        }
    }
}

/// 50 at most in a message, each once; something is removed, or nothing is
/// said.
#[test]
fn a_change_is_bounded() {
    let entries = |count: u64| json!((1..=count).map(entry_json).collect::<Vec<_>>());
    let ids = |count: u64| json!((1..=count).collect::<Vec<_>>());
    for (frame, accepted) in [
        (json!({"kind": "replaced", "entries": entries(0)}), true),
        (json!({"kind": "replaced", "entries": entries(50)}), true),
        (json!({"kind": "replaced", "entries": entries(51)}), false),
        (json!({"kind": "added", "entries": entries(51)}), false),
        (
            json!({"kind": "added", "entries": [entry_json(1), entry_json(1)]}),
            false,
        ),
        (json!({"kind": "removed", "entry_ids": ids(50)}), true),
        (json!({"kind": "removed", "entry_ids": ids(51)}), false),
        (json!({"kind": "removed", "entry_ids": []}), false),
        (json!({"kind": "removed", "entry_ids": [4, 4]}), false),
        (
            json!({"kind": "moved", "entry_id": 0, "before": null}),
            false,
        ),
        (json!({"kind": "cleared"}), false),
    ] {
        let read = accepts::<PlaybackQueueChange>(frame.clone());
        assert_eq!(read, accepted, "{frame:.80}");
    }
}

/// An entry goes right before another one, or to the end.
#[test]
fn an_entry_moves_before_another_one() {
    for (change, expected) in [
        (moved(4, Some(1)), [4, 1, 2, 3]),
        (moved(1, Some(4)), [2, 3, 1, 4]),
        (moved(2, None), [1, 3, 4, 2]),
        (moved(2, Some(3)), [1, 2, 3, 4]),
        (moved(4, None), [1, 2, 3, 4]),
        // Before itself, before one that left, or itself gone.
        (moved(2, Some(2)), [1, 2, 3, 4]),
        (moved(2, Some(9)), [1, 2, 3, 4]),
        (moved(9, Some(2)), [1, 2, 3, 4]),
        (moved(9, None), [1, 2, 3, 4]),
    ] {
        assert_eq!(
            ids(&queue(1..=4).changed(change.clone())),
            expected,
            "{change:?}"
        );
    }
    assert_eq!(
        ids(&queue(1..=199).changed(moved(199, Some(1))))[..3],
        [199, 1, 2]
    );
}

/// What is not there is not removed, what is there is not added again, and the
/// queue never goes past its bound: a server that says so breaks nothing.
#[test]
fn a_change_that_makes_no_sense_changes_nothing() {
    assert_eq!(ids(&queue([1, 2]).changed(removed(&[7]))), [1, 2]);
    assert_eq!(ids(&queue([1, 2]).changed(added([2, 3]))), [1, 2, 3]);
    let full = queue(1..=190).changed(added(300..350));
    assert_eq!(full.as_slice().len(), 199);
    assert_eq!(ids(&full)[190..192], [300, 301]);
}

/// The whole queue: `replaced`, even for nothing, then `added`.
#[test]
fn a_whole_queue_is_told_in_parts() {
    for (length, parts) in [
        (0, vec![0]),
        (50, vec![50]),
        (51, vec![50, 1]),
        (199, vec![50, 50, 50, 49]),
    ] {
        let whole = queue(1..=length);
        let told = whole.told_whole();
        let sizes = told.iter().enumerate().map(|(rank, change)| match change {
            PlaybackQueueChange::Replaced { entries } if rank == 0 => entries.as_slice().len(),
            PlaybackQueueChange::Added { entries } if rank > 0 => entries.as_slice().len(),
            other => panic!("{other:?} at {rank}"),
        });
        assert_eq!(sizes.collect::<Vec<_>>(), parts);
        // Whatever was known before.
        let known = queue(500..520);
        let read = told.into_iter().fold(known, PlaybackQueue::changed);
        assert_eq!(read, whole);
    }
}

/// Numbers that look random, the same at each run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }
}

/// The queue as its owner changes it, by rank, and the change it tells.
struct Owner {
    entries: Vec<u64>,
    last: u64,
}

impl Owner {
    fn act(&mut self, dice: &mut Dice) -> PlaybackQueueChange {
        let length = self.entries.len();
        match dice.below(8) {
            0..=2 if length <= 149 => {
                let more: Vec<u64> = (1..=1 + dice.below(50) as u64)
                    .map(|n| self.last + n)
                    .collect();
                self.last += more.len() as u64;
                self.entries.extend(&more);
                added(more)
            }
            3..=4 if length > 0 => {
                let gone: Vec<u64> = (0..=dice.below(length.min(50)))
                    .map(|_| self.entries.remove(dice.below(self.entries.len())))
                    .collect();
                removed(&gone)
            }
            5..=6 if length > 0 => {
                let entry = self.entries.remove(dice.below(length));
                let rank = dice.below(length);
                self.entries.insert(rank, entry);
                moved(entry, self.entries.get(rank + 1).copied())
            }
            _ => {
                self.entries.truncate(dice.below(51));
                PlaybackQueueChange::Replaced {
                    entries: page(self.entries.clone()),
                }
            }
        }
    }
}

/// F519: a queue never told stays unknown until it is told whole.
#[test]
fn a_difference_with_an_unknown_queue_says_nothing() {
    for change in [added([1]), removed(&[1]), moved(1, None)] {
        assert_eq!(PlaybackQueue::followed(None, change), None);
    }
    let replaced = || PlaybackQueueChange::Replaced {
        entries: page([1, 2]),
    };
    let told = PlaybackQueue::followed(None, replaced());
    assert_eq!(told, Some(queue([1, 2])));
    let told = PlaybackQueue::followed(told, added([3]));
    assert_eq!(told, Some(queue([1, 2, 3])));
    let again = PlaybackQueue::followed(told, replaced());
    assert_eq!(again, Some(queue([1, 2])));
}

/// F519: 2,000 changes at random, told as they travel: the queue is the same
/// on both sides after each of them, also for whoever arrives in the middle.
#[test]
fn both_sides_have_the_same_queue_after_any_changes() {
    let mut dice = Dice(0x2545_F491_4F6C_DD1D);
    let mut owner = Owner {
        entries: Vec::new(),
        last: 0,
    };
    let mut there = PlaybackQueue::default();
    let mut arrived: Option<PlaybackQueue> = None;
    let mut longest = 0;
    for step in 0..2_000 {
        if step % 97 == 0 {
            let whole = queue(owner.entries.clone()).told_whole();
            arrived = Some(
                whole
                    .into_iter()
                    .fold(PlaybackQueue::default(), PlaybackQueue::changed),
            );
        }
        let told = serde_json::to_string(&owner.act(&mut dice)).unwrap();
        let change: PlaybackQueueChange = serde_json::from_str(&told).unwrap();
        there = there.changed(change.clone());
        arrived = arrived.map(|queue| queue.changed(change));
        assert_eq!(ids(&there), owner.entries, "step {step}: {told:.80}");
        assert_eq!(arrived.as_ref(), Some(&there), "step {step}");
        longest = longest.max(owner.entries.len());
    }
    assert!(longest > 150, "{longest}");
}
