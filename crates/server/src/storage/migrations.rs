//! Numbered migrations, embedded in the binary.
//!
//! The schema version is kept in `PRAGMA user_version`: the migration
//! of index `i` brings the schema from version `i` to version `i + 1`.

use std::time::Instant;

use rusqlite::{Connection, Transaction};

mod mention_spans;
mod search_index;

/// A migration: its SQL script, then, if needed, a step in Rust in
/// the same transaction (what SQL cannot do, like folding a
/// text).
struct Migration {
    sql: &'static str,
    rust_step: Option<fn(&Transaction<'_>) -> rusqlite::Result<()>>,
}

/// Migration made of a single SQL script.
const fn script(sql: &'static str) -> Migration {
    Migration {
        sql,
        rust_step: None,
    }
}

/// Migrations in order; never modify a published migration,
/// always add a new one.
const MIGRATIONS: &[Migration] = &[
    script(include_str!("../../migrations/0001_initial.sql")),
    script(include_str!("../../migrations/0002_channel_policies.sql")),
    script(include_str!("../../migrations/0003_keys_and_settings.sql")),
    script(include_str!("../../migrations/0004_voice_and_mentions.sql")),
    script(include_str!("../../migrations/0005_channel_formatting.sql")),
    script(include_str!("../../migrations/0006_replies.sql")),
    script(include_str!("../../migrations/0007_reactions_and_pins.sql")),
    Migration {
        sql: include_str!("../../migrations/0008_search_index.sql"),
        rust_step: Some(search_index::index_existing_messages),
    },
    script(include_str!("../../migrations/0009_files.sql")),
    script(include_str!("../../migrations/0010_storage.sql")),
    script(include_str!("../../migrations/0011_gifs.sql")),
    script(include_str!("../../migrations/0012_storage_alert.sql")),
    script(include_str!("../../migrations/0013_messages_by_author.sql")),
    Migration {
        sql: include_str!("../../migrations/0014_mention_spans.sql"),
        rust_step: Some(mention_spans::span_existing_mentions),
    },
    script(include_str!("../../migrations/0015_profile_parts.sql")),
    script(include_str!("../../migrations/0016_avatars.sql")),
    script(include_str!("../../migrations/0017_conversations.sql")),
    script(include_str!("../../migrations/0018_blocks.sql")),
    script(include_str!("../../migrations/0019_direct_keep.sql")),
    script(include_str!("../../migrations/0020_server_photo.sql")),
    script(include_str!("../../migrations/0021_link_previews.sql")),
    script(include_str!(
        "../../migrations/0022_link_preview_settings.sql"
    )),
    script(include_str!(
        "../../migrations/0023_priority_attenuation.sql"
    )),
    script(include_str!("../../migrations/0024_video_limits.sql")),
    script(include_str!("../../migrations/0025_server_theme.sql")),
    script(include_str!("../../migrations/0026_playback.sql")),
    script(include_str!("../../migrations/0027_playlist_notes.sql")),
    script(include_str!("../../migrations/0028_last_seen.sql")),
    script(include_str!("../../migrations/0029_roles.sql")),
    script(include_str!("../../migrations/0030_settings.sql")),
    script(include_str!("../../migrations/0031_channel_access.sql")),
];

/// Applies the missing migrations, each in its transaction.
pub(crate) fn migrate(connection: &mut Connection) -> rusqlite::Result<()> {
    migrate_to(connection, MIGRATIONS.len())
}

/// Same, telling `applied` after each migration.
pub(super) fn migrate_noting(
    connection: &mut Connection,
    applied: impl FnMut(&Connection),
) -> rusqlite::Result<()> {
    migrate_with(connection, MIGRATIONS.len(), applied)
}

/// Applies the missing migrations up to version `target` included.
pub(super) fn migrate_to(connection: &mut Connection, target: usize) -> rusqlite::Result<()> {
    migrate_with(connection, target, |_| {})
}

/// Applies the missing migrations up to version `target` included, telling
/// `applied` after each. The duration of each goes to the log: on a large database, the indexing
/// of 0008 takes a few seconds at startup.
fn migrate_with(
    connection: &mut Connection,
    target: usize,
    mut applied: impl FnMut(&Connection),
) -> rusqlite::Result<()> {
    let current: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let done = usize::try_from(current).unwrap_or(0);
    let pending = MIGRATIONS.iter().take(target);
    for (version, migration) in (1_i64..).zip(pending).skip(done) {
        let started = Instant::now();
        let transaction = connection.transaction()?;
        transaction.execute_batch(migration.sql)?;
        if let Some(step) = migration.rust_step {
            step(&transaction)?;
        }
        transaction.pragma_update(None, "user_version", version)?;
        transaction.commit()?;
        let elapsed = started.elapsed().as_millis();
        tracing::info!("migration {version} applied in {elapsed} ms");
        applied(connection);
    }
    Ok(())
}

/// Schema version expected after migration, the most recent one known.
pub(crate) fn latest_version() -> i64 {
    i64::try_from(MIGRATIONS.len()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests_0004;

#[cfg(test)]
mod tests_0005;

#[cfg(test)]
mod tests_0006;

#[cfg(test)]
mod tests_0007;

#[cfg(test)]
mod tests_0008;

#[cfg(test)]
mod tests_0009;

#[cfg(test)]
mod tests_0010;

#[cfg(test)]
mod tests_0011;

#[cfg(test)]
mod tests_0012;

#[cfg(test)]
mod tests_0013;

#[cfg(test)]
mod tests_0014;

#[cfg(test)]
mod tests_0016;

#[cfg(test)]
mod tests_0020;

#[cfg(test)]
mod tests_0021;

#[cfg(test)]
mod tests_0022;

#[cfg(test)]
mod tests_0023;

#[cfg(test)]
mod tests_0024;

#[cfg(test)]
mod tests_0025;

#[cfg(test)]
mod tests_0026;

#[cfg(test)]
mod tests_0027;

#[cfg(test)]
mod tests_0028;

#[cfg(test)]
mod tests_0029;

#[cfg(test)]
mod tests_0030;

#[cfg(test)]
mod tests_0031;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_apply_once() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection).unwrap();
        migrate(&mut connection).unwrap();
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, latest_version());
    }

    #[test]
    fn voice_channel_requires_bitrate() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection).unwrap();
        let insert =
            "INSERT INTO channels (name, kind, bitrate_kbps, position) VALUES (?1, ?2, ?3, 0)";
        assert!(
            connection
                .execute(insert, ("a", "voice", None::<i64>))
                .is_err()
        );
        assert!(connection.execute(insert, ("b", "text", Some(64))).is_err());
        assert!(connection.execute(insert, ("c", "voice", Some(64))).is_ok());
    }

    /// Migration 0002 on a populated V1 database: existing channels in "since
    /// arrival" and open to everyone, floor of each user computed
    /// from their creation date.
    #[test]
    fn migration_0002_on_a_populated_v1_database() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate_to(&mut connection, 1).unwrap();
        connection
            .execute_batch(
                "INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
                 VALUES (1, zeroblob(32), 'alice', 'alice', 100, 100);
                 INSERT INTO channels (id, name, kind, position) VALUES (1, 'général', 'text', 0);
                 INSERT INTO messages (channel_id, author_id, body, created_at)
                 VALUES (1, 1, 'un', 150), (1, 1, 'deux', 250), (1, 1, 'trois', 350);
                 INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
                 VALUES (2, randomblob(32), 'bob', 'bob', 300, 300),
                        (3, randomblob(32), 'carol', 'carol', 50, 50);",
            )
            .unwrap();
        // The settings of the channels are elsewhere from version 30 on.
        migrate_to(&mut connection, 29).unwrap();
        let channel: (String, String) = connection
            .query_row("SELECT history, audience FROM channels", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(channel, ("since_join".to_owned(), "everyone".to_owned()));
        let floors: Vec<(i64, i64)> = connection
            .prepare("SELECT id, history_floor FROM users ORDER BY id")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(floors, [(1, 0), (2, 2), (3, 0)]);
        let refused = connection.execute("UPDATE channels SET audience = 'tous'", []);
        assert!(refused.is_err());
    }

    /// Rows of a two-column query.
    fn pairs<A: rusqlite::types::FromSql, B: rusqlite::types::FromSql>(
        connection: &Connection,
        sql: &str,
    ) -> Vec<(A, B)> {
        connection
            .prepare(sql)
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// Migration 0003 on a V1.1 database populated with admins and banned users: the
    /// roles become admin keys, bans go through the
    /// key, settings take the default values.
    #[test]
    fn migration_0003_on_a_database_with_admins_and_bans() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate_to(&mut connection, 2).unwrap();
        connection
            .execute_batch(
                "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
                 INSERT INTO users (id, public_key, nickname, nickname_key, role, created_at,
                                    last_seen_at)
                 VALUES (1, zeroblob(32), 'alice', 'alice', 'admin', 10, 10),
                        (2, randomblob(32), 'bob', 'bob', 'member', 20, 20),
                        (3, randomblob(32), 'carol', 'carol', 'admin', 30, 30);
                 INSERT INTO bans (user_id, banned_by, created_at, expires_at)
                 VALUES (2, 1, 40, NULL), (1, 3, 50, 99);",
            )
            .unwrap();
        migrate(&mut connection).unwrap();
        let admins: Vec<(String, i64)> = pairs(
            &connection,
            "SELECT u.nickname, h.given_at FROM role_holders h
             JOIN users u ON u.public_key = h.public_key WHERE h.role_id = 1 ORDER BY u.id",
        );
        assert_eq!(admins, [("alice".to_owned(), 10), ("carol".to_owned(), 30)]);
        let bans: Vec<(String, Option<i64>)> = pairs(
            &connection,
            "SELECT u.nickname, b.expires_at FROM bans b
             JOIN users u ON u.public_key = b.public_key ORDER BY u.id",
        );
        assert_eq!(
            bans,
            [("alice".to_owned(), Some(99)), ("bob".to_owned(), None)]
        );
        let settings: Vec<(i64, i64)> = pairs(
            &connection,
            "SELECT max_users, default_bitrate_kbps FROM settings",
        );
        assert_eq!(settings, [(50, 64)]);
        let role = connection.execute("UPDATE users SET role = 'admin'", []);
        assert!(role.is_err(), "the role column disappeared");
        let refused = connection.execute("UPDATE settings SET max_users = 0", []);
        assert!(refused.is_err());
    }
}
