//! A more recent database is refused untouched (F630); an older one is copied
//! before its migrations (F631).

mod copying;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use disvoice_protocol::Timestamp;
use rusqlite::Connection;
use tempfile::TempDir;

use super::copies::{UNFINISHED, copy_name};
use super::note::UNDER_WAY;
use super::version::version_on_disk;
use crate::provisioning::{BACKUP_DIR, moment};
use crate::storage::migrations::{latest_version, migrate_to};
use crate::storage::{SqliteStore, StoreError};

/// Version of the older databases of these tests.
const OLDER: i64 = 30;

/// A data folder.
struct Data {
    folder: TempDir,
}

impl Data {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        Self { folder }
    }

    /// A folder whose database is in version [`OLDER`], with one user.
    fn older() -> Self {
        Self::in_version(OLDER)
    }

    fn in_version(version: i64) -> Self {
        let data = Self::new();
        let mut connection = data.connect();
        migrate_to(&mut connection, usize::try_from(version).unwrap()).unwrap();
        add_user(&connection, 1);
        data
    }

    /// The files of `self` as a server killed now would leave them: the database
    /// and its WAL, not merged.
    fn killed(&self) -> Self {
        let killed = Self::new();
        for name in ["base.sqlite", "base.sqlite-wal"] {
            std::fs::copy(
                self.folder.path().join(name),
                killed.folder.path().join(name),
            )
            .unwrap();
        }
        assert!(killed.file("base.sqlite-wal").metadata().unwrap().len() > 0);
        killed
    }

    fn file(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn base(&self) -> PathBuf {
        self.file("base.sqlite")
    }

    fn backups(&self) -> PathBuf {
        self.file(BACKUP_DIR)
    }

    fn connect(&self) -> Connection {
        let connection = Connection::open(self.base()).unwrap();
        connection
            .pragma_update(None, "journal_mode", "WAL")
            .unwrap();
        connection
    }

    fn execute(&self, sql: &str) {
        self.connect().execute_batch(sql).unwrap();
    }

    /// Opens the database as the server does at `now`, then closes it.
    fn start(&self, now: i64) -> Result<(), StoreError> {
        SqliteStore::open(&self.base(), Timestamp(now)).map(drop)
    }

    /// Names of the files of `backups/`, sorted, but the note of the
    /// migrations under way.
    fn copies(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.backups()) else {
            return Vec::new();
        };
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<String> = names.filter(|name| name != UNDER_WAY).collect();
        names.sort();
        names
    }

    /// Content of each file of the folder.
    fn bytes(&self) -> BTreeMap<String, Vec<u8>> {
        let entries = std::fs::read_dir(self.folder.path()).unwrap();
        let files = entries.map(Result::unwrap).filter(|e| e.path().is_file());
        let content = files.map(|entry| {
            let name = entry.file_name().into_string().unwrap();
            (name, std::fs::read(entry.path()).unwrap())
        });
        content.collect()
    }
}

fn add_user(connection: &Connection, id: i64) {
    let insert = "INSERT INTO users (id, public_key, nickname, nickname_key, created_at)
        VALUES (?1, CAST(randomblob(32) AS BLOB), 'u' || ?1, 'u' || ?1, 0)";
    connection.execute(insert, [id]).unwrap();
}

fn users(path: &Path) -> Vec<i64> {
    let connection = Connection::open(path).unwrap();
    let mut read = connection
        .prepare("SELECT id FROM users ORDER BY id")
        .unwrap();
    let rows = read.query_map([], |row| row.get(0)).unwrap();
    rows.map(Result::unwrap).collect()
}

fn name(now: i64, version: i64) -> String {
    copy_name(Timestamp(now), 0, version)
}

/// Name of a backup made before a deletion (F84).
fn before_deletion(now: i64) -> String {
    format!("disvoice-{}.sqlite", moment(Timestamp(now), 0))
}

#[test]
fn only_a_database_has_a_version() {
    let data = Data::new();
    assert_eq!(version_on_disk(&data.base()).unwrap(), None);
    std::fs::write(data.base(), b"").unwrap();
    assert_eq!(version_on_disk(&data.base()).unwrap(), None);
    std::fs::write(data.base(), [b'x'; 200]).unwrap();
    assert_eq!(version_on_disk(&data.base()).unwrap(), None);
    let older = Data::older();
    assert_eq!(version_on_disk(&older.base()).unwrap(), Some(OLDER));
}

/// After a clean stop: not one file created, not one byte changed.
#[test]
fn a_more_recent_database_is_refused_untouched() {
    let data = Data::new();
    data.start(0).unwrap();
    let newer = latest_version() + 1;
    data.execute(&format!("PRAGMA user_version = {newer}"));
    let before = data.bytes();
    assert_eq!(before.len(), 1);

    let refused = data.start(0).unwrap_err().to_string();
    assert_eq!(data.bytes(), before);
    assert!(!data.backups().exists());
    for expected in [
        format!("is in version {newer}"),
        format!("only knows versions up to {}", latest_version()),
        "Update the server".to_owned(),
        "holds no copy".to_owned(),
    ] {
        assert!(refused.contains(&expected), "{expected}: {refused}");
    }
}

/// After a kill, the more recent version is in the WAL alone: it is seen, and
/// neither file changes.
#[test]
fn a_more_recent_version_still_in_the_wal_is_refused_untouched() {
    let source = Data::new();
    source.start(0).unwrap();
    let connection = source.connect();
    let newer = latest_version() + 1;
    connection
        .pragma_update(None, "user_version", newer)
        .unwrap();
    let data = source.killed();
    let before = data.bytes();
    assert_eq!(
        before["base.sqlite"][60..64],
        i32::try_from(latest_version()).unwrap().to_be_bytes(),
        "the file alone does not say it"
    );

    for _ in 0..2 {
        let refused = data.start(0).unwrap_err().to_string();
        assert!(
            refused.contains(&format!("is in version {newer}")),
            "{refused}"
        );
        let mut after = data.bytes();
        // The index of the WAL, which SQLite builds again at will.
        after.remove("base.sqlite-shm");
        assert_eq!(after, before);
    }
}

/// The copy to put back is the most recent one that this server can open.
#[test]
fn the_refusal_names_the_copy_to_put_back() {
    let data = Data::older();
    data.start(1000).unwrap();
    let good = data.backups().join(name(1000, OLDER));
    let known = latest_version();
    let newer = known + 1;
    data.execute(&format!("PRAGMA user_version = {newer}"));
    // More recent, but of a version this server does not know, not a
    // database, unfinished, or whose name is not the one of a copy.
    std::fs::copy(data.base(), data.backups().join(name(5000, newer))).unwrap();
    std::fs::write(data.backups().join(name(4000, known)), b"cut").unwrap();
    std::fs::copy(&good, data.backups().join(UNFINISHED)).unwrap();
    std::fs::copy(&good, data.backups().join(before_deletion(6000))).unwrap();

    let refused = data.start(0).unwrap_err().to_string();
    let advice = format!(
        "copy {} to {}, with the same owner (cp -p)",
        good.display(),
        data.base().display()
    );
    assert!(refused.contains(&advice), "{refused}");
    assert!(
        refused.contains("Everything written since that copy is lost"),
        "{refused}"
    );

    // Followed to the letter, the advice gives a server that starts.
    std::fs::copy(&good, data.base()).unwrap();
    data.start(7000).unwrap();
    assert_eq!(users(&data.base()), [1]);
}
