//! Migration 0014 on a database populated in version 13: the mentions
//! already kept get their spans, under the nickname their user carries on
//! the day of the migration; nobody else gets one, and `message_mentions`
//! does not change (F282).

use rusqlite::Connection;

use super::{migrate, migrate_to};

/// Rows of `mention_spans`: (message, rank, start, length, user).
fn spans(connection: &Connection) -> Vec<(i64, i64, i64, i64, i64)> {
    connection
        .prepare("SELECT message_id, rank, start, length, user_id FROM mention_spans ORDER BY 1, 2")
        .unwrap()
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn mentions(connection: &Connection) -> Vec<(i64, i64)> {
    connection
        .prepare("SELECT message_id, user_id FROM message_mentions ORDER BY 1, 2")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// Message 1 mentions bob twice (two spans) and is written by alice, who
/// writes her own nickname (no span). Message 2 mentions carol, renamed
/// since: no span. Message 3 names dave, who was not mentioned: no span.
/// Message 4 mentions erin under « carol », a nickname that erin left and
/// that frank took since: no span, for either of them. Message 6 mentions
/// jean, not « Jean Paul » (who could not read it): the longest nickname
/// still wins, so `@jean paul` gives jean no span.
#[test]
fn kept_mentions_get_their_spans_and_nothing_else() {
    let mut connection = Connection::open_in_memory().unwrap();
    migrate_to(&mut connection, 13).unwrap();
    connection
        .execute_batch(
            "INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, randomblob(32), 'alice', 'alice', 0, 0),
                    (2, randomblob(32), 'bob', 'bob', 0, 0),
                    (3, randomblob(32), 'caroline', 'caroline', 0, 0),
                    (4, randomblob(32), 'dave', 'dave', 0, 0),
                    (5, randomblob(32), 'erin', 'erin', 0, 0),
                    (6, randomblob(32), 'carol', 'carol', 0, 0),
                    (7, randomblob(32), 'Jean Paul', 'jean paul', 0, 0),
                    (8, randomblob(32), 'jean', 'jean', 0, 0);
             INSERT INTO channels (id, name, kind, position) VALUES (1, 'général', 'text', 0);
             INSERT INTO messages (id, channel_id, author_id, body, created_at)
             VALUES (1, 1, 1, '🎉 @Bob et @bob, moi @alice', 0),
                    (2, 1, 1, '@carol tu viens ?', 0),
                    (3, 1, 1, '@dave ici', 0),
                    (4, 1, 1, '@carol ou pas', 0),
                    (5, 1, 1, '`@bob` dans du code', 0),
                    (6, 1, 1, '@jean paul et @jean', 0);
             INSERT INTO message_mentions (message_id, user_id)
             VALUES (1, 2), (2, 3), (4, 5), (5, 2), (6, 8);",
        )
        .unwrap();
    let before = mentions(&connection);
    migrate(&mut connection).unwrap();
    assert_eq!(
        spans(&connection),
        [(1, 0, 2, 4, 2), (1, 1, 10, 4, 2), (6, 0, 14, 5, 8)]
    );
    assert_eq!(mentions(&connection), before);
}

/// A nickname that may hold `@` and a space: `@ab @cd` gives one span to
/// « ab @cd », none overlapping to « cd ». A stored nickname that breaks
/// the rules (« x ») does not stop the migration: that user is no
/// candidate, the other messages get their spans.
#[test]
fn overlaps_and_broken_nicknames_do_not_stop_the_migration() {
    let mut connection = Connection::open_in_memory().unwrap();
    migrate_to(&mut connection, 13).unwrap();
    connection
        .execute_batch(
            "INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, randomblob(32), 'alice', 'alice', 0, 0),
                    (2, randomblob(32), 'ab @cd', 'ab @cd', 0, 0),
                    (3, randomblob(32), 'cd', 'cd', 0, 0),
                    (4, randomblob(32), 'x', 'x', 0, 0);
             INSERT INTO channels (id, name, kind, position) VALUES (1, 'général', 'text', 0);
             INSERT INTO messages (id, channel_id, author_id, body, created_at)
             VALUES (1, 1, 1, '@ab @cd', 0),
                    (2, 1, 1, '@x salut', 0),
                    (3, 1, 1, 'puis @cd', 0);
             INSERT INTO message_mentions (message_id, user_id)
             VALUES (1, 2), (1, 3), (2, 4), (3, 3);",
        )
        .unwrap();
    migrate(&mut connection).unwrap();
    assert_eq!(spans(&connection), [(1, 0, 0, 7, 2), (3, 0, 5, 3, 3)]);
}
