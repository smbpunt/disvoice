//! Retention of a channel: the pages it reads never change what leaves, and
//! a pass with nothing to remove writes nothing.

use super::*;
use crate::cleanup::Candidate;

const DURATIONS: [Retention; 5] = [
    Retention::Forever,
    Retention::Days7,
    Retention::Days30,
    Retention::Days90,
    Retention::Days365,
];

/// Messages of every kind around each duration, in an order of dates that
/// is not the one of the ids, two by two at the same date.
fn post_every_kind<S: Store>(f: &mut Fixture<S>) {
    for days in [90, 7, 365, 0, 30] {
        for age in [days * DAY + 1, days * DAY] {
            for (text, sizes) in [(true, &[][..]), (true, &[10, 20]), (false, &[30])] {
                f.post(0, age, text, sizes);
                let pinned = f.post(0, age, text, sizes);
                f.store.insert_pin(pinned).unwrap();
                f.post(1, age, text, sizes);
            }
        }
    }
}

/// Every message of both channels, with its files.
fn left<S: Store>(f: &Fixture<S>) -> BTreeMap<MessageId, Candidate> {
    let of = |id: ChannelId| {
        let reading = f.store.candidates(Reach::Channel(id), Page::ALL);
        reading.unwrap().messages
    };
    let all = f.channels.iter().flat_map(|id| of(*id));
    all.map(|message| (message.id, message)).collect()
}

/// `messages` once what `plan` selects among all of them is removed.
fn after_plan(
    mut messages: BTreeMap<MessageId, Candidate>,
    target: CleanupTarget,
) -> (BTreeMap<MessageId, Candidate>, CleanupCount) {
    let all: Vec<Candidate> = messages.values().cloned().collect();
    let selection = plan::plan(target, NOW, &all);
    for (_, id) in &selection.deleted {
        messages.remove(id);
    }
    for (_, id, files) in &selection.stripped {
        let message = messages.get_mut(id).unwrap();
        message.files.retain(|(file, _)| !files.contains(file));
    }
    (messages, selection.count)
}

fn every_mix_of_durations<S: Store>(open: impl Fn() -> S) {
    let backups = tempfile::tempdir().unwrap();
    for keep_files in DURATIONS {
        for keep_messages in DURATIONS {
            for batch in [Some(1), Some(4), None] {
                let mut f = fixture(open());
                post_every_kind(&mut f);
                let target = CleanupTarget::Retention {
                    channel_id: f.channels[0],
                    keep_files,
                    keep_messages,
                };
                let (expected, count) = after_plan(left(&f), target);
                assert_eq!(preview(&f.store, target, NOW).unwrap().count, count);
                let removed = run(&mut f.store, target, batch, backups.path()).unwrap();
                assert_eq!(removed.count, count, "{target:?}, pages of {batch:?}");
                assert_eq!(left(&f), expected, "{target:?}, pages of {batch:?}");
                let again = run(&mut f.store, target, batch, backups.path()).unwrap();
                assert_eq!(again, Removed::default(), "{target:?}: nothing left");
            }
        }
    }
}

/// F258: whatever the two durations and the size of the pages, what leaves
/// is what the plan says of every message of the channel.
#[test]
fn every_mix_of_durations_on_both_stores() {
    every_mix_of_durations(MemoryStore::default);
    every_mix_of_durations(|| SqliteStore::open_in_memory().unwrap());
}

/// A pass with nothing to remove opens no write transaction: it goes
/// through while another connection holds the write lock of the database.
#[test]
fn a_pass_with_nothing_to_remove_never_writes() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("base.db");
    let mut f = fixture(SqliteStore::open(&path).unwrap());
    f.post(0, DAY, true, &[10]);
    f.post(0, 30 * DAY, true, &[]);
    let pinned = f.post(0, 30 * DAY, false, &[20]);
    f.store.insert_pin(pinned).unwrap();
    let lock = rusqlite::Connection::open(&path).unwrap();
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    let other = rusqlite::Connection::open(&path).unwrap();
    other.busy_timeout(std::time::Duration::ZERO).unwrap();
    assert!(other.execute_batch("BEGIN IMMEDIATE").is_err(), "locked");
    let files_only = CleanupTarget::Retention {
        channel_id: f.channels[0],
        keep_files: Retention::Days7,
        keep_messages: Retention::Forever,
    };
    let both = CleanupTarget::Retention {
        channel_id: f.channels[0],
        keep_files: Retention::Days90,
        keep_messages: Retention::Days90,
    };
    let days = Days::new(7).unwrap();
    let direct = CleanupTarget::DirectMessagesOlderThan { days };
    for target in [files_only, both, direct] {
        let removed = run(&mut f.store, target, batch_size(target), folder.path());
        assert_eq!(removed.unwrap(), Removed::default(), "{target:?}");
    }
}
