//! Migration 0013 on a database populated in version 12: the query that
//! counts the messages of an author is answered by the covering index
//! `messages_by_author (author_id, channel_id)` alone: no scan of the table,
//! no read of a row of `messages`.

use rusqlite::Connection;

use super::{migrate, migrate_to};
use crate::storage::sqlite::profile::MESSAGE_COUNT_SQL;

#[test]
fn messages_are_counted_through_the_author_index() {
    let mut connection = Connection::open_in_memory().unwrap();
    migrate_to(&mut connection, 12).unwrap();
    connection
        .execute_batch(
            "INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, zeroblob(32), 'alice', 'alice', 0, 0);
             INSERT INTO channels (id, name, kind, position) VALUES (1, 'général', 'text', 0);
             INSERT INTO messages (channel_id, author_id, body, created_at)
             VALUES (1, 1, 'un', 0), (1, 1, 'deux', 0);",
        )
        .unwrap();
    migrate(&mut connection).unwrap();
    let count: i64 = connection
        .query_row(MESSAGE_COUNT_SQL, [1], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 2);
    let mut statement = connection
        .prepare(&format!("EXPLAIN QUERY PLAN {MESSAGE_COUNT_SQL}"))
        .unwrap();
    let plan: Vec<String> = statement
        .query_map([1], |row| row.get(3))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let on_messages: Vec<&String> = plan
        .iter()
        .filter(|step| step.contains(" messages "))
        .collect();
    assert_eq!(
        on_messages,
        ["SEARCH messages USING COVERING INDEX messages_by_author \
             (author_id=? AND channel_id=?)"],
        "{plan:?}"
    );
}
