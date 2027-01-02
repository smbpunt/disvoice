//! The copy made before the migrations (F631): whole, private, three kept, and
//! no useless one.

use disvoice_protocol::Timestamp;
use rusqlite::Connection;

use super::{Data, OLDER, add_user, before_deletion, name, users};
use crate::storage::migrations::latest_version;
use crate::storage::upgrade::check;
use crate::storage::upgrade::copies::{KEPT_COPIES, UNFINISHED, latest_copy};
use crate::storage::upgrade::note::UNDER_WAY;
use crate::storage::upgrade::version::version_on_disk;

/// The copy holds what was only in the WAL, in the version before the
/// migration; the database is migrated.
#[test]
fn the_copy_is_whole_with_what_the_wal_holds() {
    let source = Data::older();
    let connection = source.connect();
    add_user(&connection, 2);
    let data = source.killed();
    let alone = Data::new();
    std::fs::copy(data.base(), alone.base()).unwrap();
    assert_eq!(users(&alone.base()), [1], "the file alone lacks the second");

    data.start(1000).unwrap();
    assert_eq!(data.copies(), [name(1000, OLDER)]);
    let copy = data.backups().join(name(1000, OLDER));
    assert_eq!(version_on_disk(&copy).unwrap(), Some(OLDER));
    assert_eq!(users(&copy), [1, 2]);
    let check: String = Connection::open(&copy)
        .unwrap()
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap();
    assert_eq!(check, "ok");
    assert_eq!(
        version_on_disk(&data.base()).unwrap(),
        Some(latest_version())
    );
    assert_eq!(users(&data.base()), [1, 2]);
}

/// Another connection that reads keeps the WAL from being merged: the copy is
/// whole all the same.
#[test]
fn the_copy_is_whole_when_the_wal_cannot_be_merged() {
    let data = Data::older();
    let reader = data.connect();
    reader.execute_batch("BEGIN; SELECT * FROM users").unwrap();
    add_user(&data.connect(), 2);
    let mut connection = data.connect();
    let upgrade = check(&data.base()).unwrap().unwrap();
    upgrade
        .run(&mut connection, &data.base(), Timestamp(1000))
        .unwrap();
    assert_eq!(users(&data.backups().join(name(1000, OLDER))), [1, 2]);
}

#[cfg(unix)]
#[test]
fn the_copy_is_readable_by_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let data = Data::older();
    data.start(1000).unwrap();
    let copy = data.backups().join(name(1000, OLDER));
    let mode = copy.metadata().unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_new_or_up_to_date_database_is_not_copied() {
    let data = Data::new();
    data.start(0).unwrap();
    data.start(1000).unwrap();
    assert!(!data.backups().exists());
}

/// Three copies are kept, whatever the clock says; the backups made before a
/// deletion and the other files are not theirs to delete.
#[test]
fn three_copies_are_kept_beside_the_other_backups() {
    let data = Data::older();
    std::fs::create_dir(data.backups()).unwrap();
    let others = ["before-migration-notes.txt".to_owned()]
        .into_iter()
        .chain((0..10).map(|second| before_deletion(second * 1000)));
    for other in others.clone() {
        std::fs::write(data.backups().join(other), b"kept").unwrap();
    }
    for second in 1..=4 {
        std::fs::write(data.backups().join(name(second * 1000, 7)), b"old").unwrap();
    }
    // The clock went back: the new copy looks like the oldest one.
    data.start(0).unwrap();
    let mut expected = vec![name(0, OLDER), name(3000, 7), name(4000, 7)];
    assert_eq!(expected.len(), KEPT_COPIES);
    expected.extend(others);
    expected.sort();
    assert_eq!(data.copies(), expected);
}

/// The copy fails: nothing is migrated, and the refusal says what it needs.
#[test]
fn without_a_copy_nothing_is_migrated() {
    let data = Data::older();
    // A file where the folder should be.
    std::fs::write(data.backups(), b"").unwrap();
    let refused = data.start(1000).unwrap_err().to_string();
    assert_eq!(version_on_disk(&data.base()).unwrap(), Some(OLDER));
    for expected in ["Nothing was migrated", "The copy needs 1 MiB"] {
        assert!(refused.contains(expected), "{refused}");
    }
    std::fs::remove_file(data.backups()).unwrap();
    data.start(1000).unwrap();
    assert_eq!(data.copies().len(), 1);
}

/// SQLite itself fails on the way: no unfinished copy is left, and the older
/// copies stay.
#[test]
fn a_copy_that_fails_on_the_way_deletes_nothing() {
    let data = Data::older();
    std::fs::create_dir(data.backups()).unwrap();
    let old: Vec<String> = (1..=3).map(|second| name(second * 1000, 7)).collect();
    for old in &old {
        std::fs::write(data.backups().join(old), b"old").unwrap();
    }
    // The pages of `users` are destroyed, not the header.
    let page: u32 = data
        .connect()
        .query_row(
            "SELECT rootpage FROM sqlite_master WHERE name = 'users'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let page = usize::try_from(page).unwrap();
    let mut bytes = std::fs::read(data.base()).unwrap();
    bytes[(page - 1) * 4096..page * 4096].fill(0xff);
    std::fs::write(data.base(), bytes).unwrap();

    let refused = data.start(9000).unwrap_err().to_string();
    assert!(refused.contains("Nothing was migrated"), "{refused}");
    assert_eq!(data.copies(), old);
    assert_eq!(version_on_disk(&data.base()).unwrap(), Some(OLDER));
}

/// Cut on the way, a copy is never taken for a good one: the next start makes
/// another one.
#[test]
fn an_interrupted_copy_is_replaced() {
    let data = Data::older();
    std::fs::create_dir(data.backups()).unwrap();
    std::fs::copy(data.base(), data.backups().join(UNFINISHED)).unwrap();
    assert_eq!(latest_copy(&data.backups(), OLDER), None);
    data.start(1000).unwrap();
    assert_eq!(data.copies(), [name(1000, OLDER)]);
}

/// A migration that fails again and again makes one copy only; once the
/// database changed, its copy is made again.
#[test]
fn repeated_failures_keep_the_good_copies() {
    let data = Data::older();
    std::fs::create_dir(data.backups()).unwrap();
    for old in [name(1000, 7), name(2000, 8)] {
        std::fs::write(data.backups().join(old), b"old").unwrap();
    }
    // Migration 0031 creates this table.
    data.execute("CREATE TABLE channel_access (id INTEGER)");
    for second in 10..15 {
        assert!(data.start(second * 1000).is_err());
        assert_eq!(version_on_disk(&data.base()).unwrap(), Some(OLDER));
    }
    let first = [name(1000, 7), name(2000, 8), name(10_000, OLDER)];
    assert_eq!(data.copies(), first);

    add_user(&data.connect(), 2);
    assert!(data.start(20_000).is_err());
    let second = [name(2000, 8), name(10_000, OLDER), name(20_000, OLDER)];
    assert_eq!(data.copies(), second);
    assert_eq!(users(&data.backups().join(&second[2])), [1, 2]);

    data.execute("DROP TABLE channel_access");
    data.start(30_000).unwrap();
    assert_eq!(data.copies().len(), KEPT_COPIES);
}

/// Migrations that stop on the way, again and again: the only copy is the one
/// from before the first of them, until a server has run on the database.
#[test]
fn migrations_cut_on_the_way_keep_the_copy_from_before_the_first() {
    let data = Data::in_version(OLDER - 1);
    data.execute("CREATE TABLE channel_access (id INTEGER)");
    for second in 1..=4 {
        assert!(data.start(second * 1000).is_err());
        assert_eq!(version_on_disk(&data.base()).unwrap(), Some(OLDER));
    }
    assert_eq!(data.copies(), [name(1000, OLDER - 1)]);

    // A server that knows this version ran meanwhile, whatever it did with a
    // note it may not know.
    add_user(&data.connect(), 2);
    assert!(data.start(9000).is_err());
    assert_eq!(data.copies(), [name(1000, OLDER - 1), name(9000, OLDER)]);
    assert_eq!(users(&data.backups().join(name(9000, OLDER))), [1, 2]);

    data.execute("DROP TABLE channel_access");
    data.start(10_000).unwrap();
    assert!(!data.backups().join(UNDER_WAY).exists());
}
