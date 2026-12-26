use super::*;

const HOUR: i64 = 60 * 60 * 1000;
const NOW: Timestamp = Timestamp(1_000 * DAY_MS);

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn file(id: u64) -> FileId {
    FileId::new(id).unwrap()
}

/// Message `id` of channel `channel`, sent `age` milliseconds before `NOW`.
fn message(id: u64, channel_id: u64, age: i64, files: &[(u64, u64)]) -> Candidate {
    Candidate {
        id: MessageId::new(id).unwrap(),
        channel: channel(channel_id),
        created_at: Timestamp(NOW.0 - age),
        pinned: false,
        has_text: true,
        files: files.iter().map(|(id, size)| (file(*id), *size)).collect(),
    }
}

fn without_text(candidate: Candidate) -> Candidate {
    Candidate {
        has_text: false,
        ..candidate
    }
}

fn pinned(candidate: Candidate) -> Candidate {
    Candidate {
        pinned: true,
        ..candidate
    }
}

fn count(messages: u64, files: u64, bytes: u64) -> CleanupCount {
    CleanupCount {
        messages,
        files,
        bytes,
    }
}

fn retention(keep_files: Retention, keep_messages: Retention) -> CleanupTarget {
    CleanupTarget::Retention {
        channel_id: channel(1),
        keep_files,
        keep_messages,
    }
}

fn ids(selection: &Selection) -> (Vec<u64>, Vec<(u64, Vec<u64>)>) {
    let deleted = selection.deleted.iter().map(|(_, id)| id.get()).collect();
    let stripped = selection.stripped.iter().map(|(_, id, files)| {
        let files = files.iter().map(|file| file.get()).collect();
        (id.get(), files)
    });
    (deleted, stripped.collect())
}

/// F256: emptying a channel removes all its messages, pinned included, and
/// their files; other channels stay.
#[test]
fn emptying_a_channel_takes_everything_of_it() {
    let messages = [
        pinned(message(1, 1, 0, &[(1, 10)])),
        message(2, 1, 0, &[]),
        message(3, 2, 0, &[(2, 5)]),
    ];
    let target = CleanupTarget::ChannelMessages {
        channel_id: channel(1),
    };
    let selection = plan(target, NOW, &messages);
    assert_eq!(ids(&selection), (vec![1, 2], vec![]));
    assert_eq!(selection.count, count(2, 1, 10));
    assert_eq!(reach(target, NOW), Reach::Channel(channel(1)));
    assert!(backs_up(target));
}

/// F247, F256: the files of a channel leave, the messages stay, except a
/// message without text that loses its last file.
#[test]
fn the_files_of_a_channel_leave_and_their_messages_stay() {
    let messages = [
        message(1, 1, 0, &[(1, 10), (2, 20)]),
        without_text(message(2, 1, 0, &[(3, 30)])),
        pinned(message(3, 1, 0, &[(4, 40)])),
        message(4, 2, 0, &[(5, 50)]),
    ];
    let target = CleanupTarget::ChannelFiles {
        channel_id: channel(1),
    };
    let selection = plan(target, NOW, &messages);
    assert_eq!(
        ids(&selection),
        (vec![2], vec![(1, vec![1, 2]), (3, vec![4])])
    );
    assert_eq!(selection.count, count(1, 4, 100));
}

/// F256: « plus de N jours » on the whole server: exactly N days stays.
#[test]
fn files_older_than_n_days_on_the_whole_server() {
    let days = Days::new(7).unwrap();
    let messages = [
        message(1, 1, 7 * DAY_MS + 1, &[(1, 10)]),
        message(2, 2, 7 * DAY_MS, &[(2, 20)]),
        without_text(message(3, 3, 8 * DAY_MS, &[(3, 30)])),
    ];
    let target = CleanupTarget::FilesOlderThan { days };
    let selection = plan(target, NOW, &messages);
    assert_eq!(ids(&selection), (vec![3], vec![(1, vec![1])]));
    assert_eq!(selection.count, count(1, 2, 40));
    assert_eq!(
        reach(target, NOW),
        Reach::FilesBefore(Timestamp(NOW.0 - 7 * DAY_MS))
    );
}

/// F256: one file; the message without text that carried only it leaves.
#[test]
fn a_single_file() {
    let messages = [message(1, 1, 0, &[(1, 10), (2, 20)])];
    let target = CleanupTarget::File { file_id: file(2) };
    let selection = plan(target, NOW, &messages);
    assert_eq!(ids(&selection), (vec![], vec![(1, vec![2])]));
    assert_eq!(selection.count, count(0, 1, 20));
    let alone = [without_text(message(1, 1, 0, &[(2, 20)]))];
    let selection = plan(target, NOW, &alone);
    assert_eq!(ids(&selection), (vec![1], vec![]));
    assert_eq!(selection.count, count(1, 1, 20));
    assert!(
        plan(CleanupTarget::File { file_id: file(9) }, NOW, &alone)
            .deleted
            .is_empty()
    );
}

/// F258: 7 days kept: a message of 6 days 23 h stays, one of 7 days 1 h
/// leaves; a pinned message and its files are spared.
#[test]
fn the_retention_spares_pinned_messages() {
    let messages = [
        message(1, 1, 7 * DAY_MS - HOUR, &[(1, 10)]),
        message(2, 1, 7 * DAY_MS + HOUR, &[(2, 20)]),
        pinned(message(3, 1, 30 * DAY_MS, &[(3, 30)])),
        message(4, 2, 30 * DAY_MS, &[(4, 40)]),
    ];
    let both = retention(Retention::Days7, Retention::Days7);
    let selection = plan(both, NOW, &messages);
    assert_eq!(ids(&selection), (vec![2], vec![]));
    assert_eq!(selection.count, count(1, 1, 20));
    let files_only = retention(Retention::Days7, Retention::Forever);
    let selection = plan(files_only, NOW, &messages);
    assert_eq!(ids(&selection), (vec![], vec![(2, vec![2])]));
    let forever = retention(Retention::Forever, Retention::Forever);
    assert_eq!(plan(forever, NOW, &messages), Selection::default());
    assert_eq!(reach(forever, NOW), Reach::Nothing);
    assert!(!backs_up(both));
}

/// The shorter of the two retentions bounds what is read; past the one of
/// the messages, only those carrying files are.
#[test]
fn the_reach_of_a_retention_is_its_shorter_delay() {
    let days = |days: i64| Timestamp(NOW.0 - days * DAY_MS);
    let read = |before, messages_before| Reach::Retention {
        channel: channel(1),
        before,
        messages_before,
    };
    let (month, year) = (Retention::Days30, Retention::Days365);
    let cases = [
        (month, year, read(days(30), Some(days(365)))),
        (year, month, read(days(30), Some(days(30)))),
        (month, Retention::Forever, read(days(30), None)),
        (Retention::Forever, month, read(days(30), Some(days(30)))),
    ];
    for (keep_files, keep_messages, expected) in cases {
        assert_eq!(reach(retention(keep_files, keep_messages), NOW), expected);
    }
    assert_eq!(retention_days(Retention::Days90), Some(90));
    assert_eq!(retention_days(Retention::Forever), None);
}

/// F258, F247: files kept 7 days and messages 30 days: at 10 days, a
/// message without text loses its files and leaves with them, a message
/// with text stays without them; the other way round, the message leaves
/// with its files.
#[test]
fn files_and_messages_kept_for_different_delays() {
    let age = 10 * DAY_MS;
    let messages = [
        without_text(message(1, 1, age, &[(1, 10)])),
        message(2, 1, age, &[(2, 20)]),
    ];
    let files_shorter = retention(Retention::Days7, Retention::Days30);
    let selection = plan(files_shorter, NOW, &messages);
    assert_eq!(ids(&selection), (vec![1], vec![(2, vec![2])]));
    assert_eq!(selection.count, count(1, 2, 30));
    let messages_shorter = retention(Retention::Days30, Retention::Days7);
    let selection = plan(messages_shorter, NOW, &messages);
    assert_eq!(ids(&selection), (vec![1, 2], vec![]));
    assert_eq!(selection.count, count(2, 2, 30));
    // Read by pages: only the retention works so.
    assert_eq!(batch_size(files_shorter), Some(RETENTION_BATCH));
    let channel_id = channel(1);
    assert_eq!(
        batch_size(CleanupTarget::ChannelMessages { channel_id }),
        None
    );
}

/// F368, F370: the purge of the direct messages of N days (and the
/// retention built from `keep`) removes the messages older than N days
/// with their files, pinned spared, read among the conversations only.
#[test]
fn what_leaves_the_conversations_for_a_given_duration() {
    let target = direct_retention(Retention::Days7).unwrap();
    assert_eq!(
        target,
        CleanupTarget::DirectMessagesOlderThan {
            days: Days::new(7).unwrap()
        }
    );
    assert_eq!(
        reach(target, NOW),
        Reach::Conversations(Timestamp(NOW.0 - 7 * DAY_MS))
    );
    let messages = [
        message(1, 5, 8 * DAY_MS, &[(1, 10), (2, 5)]),
        message(2, 6, 7 * DAY_MS + HOUR, &[]),
        message(3, 5, 6 * DAY_MS, &[(3, 7)]),
        pinned(message(4, 6, 30 * DAY_MS, &[(4, 100)])),
        without_text(message(5, 5, 7 * DAY_MS - HOUR, &[(5, 1)])),
    ];
    let selection = plan(target, NOW, &messages);
    assert_eq!(ids(&selection), (vec![1, 2], Vec::new()));
    assert_eq!(selection.count, count(2, 2, 15));
    assert_eq!(direct_retention(Retention::Forever), None);
    assert_eq!(batch_size(target), Some(RETENTION_BATCH));
}
