//! Migration 0006 sur une base peuplée en version 5 (V1.4 et `0005`, T60).

use rusqlite::Connection;

use super::{migrate, migrate_to};

/// Les messages existants ne sont pas des réponses et ne changent pas ; une
/// réponse garde l'identifiant du message cité même s'il est supprimé ; un
/// identifiant nul ou négatif est refusé.
#[test]
fn migration_0006_on_a_populated_0005_database() {
    let mut connection = Connection::open_in_memory().unwrap();
    migrate_to(&mut connection, 5).unwrap();
    connection
        .execute_batch(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, zeroblob(32), 'alice', 'alice', 10, 10),
                    (2, randomblob(32), 'bob', 'bob', 20, 20);
             INSERT INTO channels (id, name, kind, bitrate_kbps, position, formatting)
             VALUES (1, 'général', 'text', NULL, 0, 'disabled');
             INSERT INTO messages (id, channel_id, author_id, body, created_at, mentions_everyone)
             VALUES (1, 1, 1, 'un', 30, 0), (2, 1, 1, '@tous deux', 40, 1);
             INSERT INTO message_mentions (message_id, user_id) VALUES (1, 2);
             INSERT INTO read_states (user_id, channel_id, last_read_message_id)
             VALUES (2, 1, 1);",
        )
        .unwrap();
    migrate(&mut connection).unwrap();
    let rows: Vec<(i64, String, Option<i64>, i64)> = connection
        .prepare("SELECT id, body, reply_to, mentions_everyone FROM messages ORDER BY id")
        .unwrap()
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        rows,
        [
            (1, "un".to_owned(), None, 0),
            (2, "@tous deux".to_owned(), None, 1)
        ]
    );
    let kept: (i64, i64) = connection
        .query_row(
            "SELECT (SELECT COUNT(*) FROM message_mentions),
                    (SELECT last_read_message_id FROM read_states)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(kept, (1, 1));
    let insert = "INSERT INTO messages (channel_id, author_id, body, created_at, reply_to)
                  VALUES (1, 2, 'réponse', 50, ?1)";
    assert!(connection.execute(insert, [1]).is_ok());
    assert!(connection.execute(insert, [0]).is_err());
    assert!(connection.execute(insert, [-3]).is_err());
    // Le message cité peut disparaître : la réponse garde son identifiant.
    connection
        .execute("DELETE FROM messages WHERE id = 1", [])
        .unwrap();
    let target: Option<i64> = connection
        .query_row("SELECT reply_to FROM messages WHERE id = 3", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(target, Some(1));
}
