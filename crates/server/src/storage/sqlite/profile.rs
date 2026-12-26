//! Profiles (F277 to F283, F307, F314): nickname, arrival, number of
//! messages and of members.

use disvoice_protocol::{MemberCount, Nickname, Timestamp, UserId};
use rusqlite::params;

use super::{SqliteStore, decode, id_to_sql};
use crate::profile::{MemberCounter, MemberStats, NicknameWriter};
use crate::storage::StoreError;

/// Messages of an author in the channels, counted through the covering index
/// `messages_by_author (author_id, channel_id)` (migration 0013): one range of
/// the index per channel of the layout, without reading a row of `messages`
/// nor looking up `channels` once per message. Those of the conversations
/// are left out: a count that grows would betray a private activity (F330);
/// so are the notes of the playbacks, which the member did not write (F539).
/// The notes are subtracted, led by their own table (`CROSS JOIN` keeps that
/// order): a `NOT EXISTS` would look them up once per message of the author.
pub(in crate::storage) const MESSAGE_COUNT_SQL: &str = "SELECT
    (SELECT COUNT(*) FROM messages
     WHERE author_id = ?1
       AND channel_id IN (SELECT id FROM channels WHERE place = 'layout'))
    - (SELECT COUNT(*) FROM playback_notes n CROSS JOIN messages m ON m.id = n.message_id
       WHERE m.author_id = ?1
         AND m.channel_id IN (SELECT id FROM channels WHERE place = 'layout'))";

/// Count read from the database, as a protocol value.
fn count_from_sql(value: i64) -> Result<MemberCount, StoreError> {
    decode(MemberCount::new(decode(u64::try_from(value))?))
}

impl MemberCounter for SqliteStore {
    fn member_count(&self) -> Result<MemberCount, StoreError> {
        let count: i64 = self
            .connection
            .query_row("SELECT COUNT(*) FROM users", [], |row| row.get(0))?;
        count_from_sql(count)
    }
}

impl MemberStats for SqliteStore {
    fn member_since(&self, user: UserId) -> Result<Timestamp, StoreError> {
        let at: i64 = self.connection.query_row(
            "SELECT created_at FROM users WHERE id = ?1",
            [id_to_sql(user)?],
            |row| row.get(0),
        )?;
        Ok(Timestamp(at))
    }

    fn message_count(&self, user: UserId) -> Result<MemberCount, StoreError> {
        let count: i64 =
            self.connection
                .query_row(MESSAGE_COUNT_SQL, [id_to_sql(user)?], |row| row.get(0))?;
        count_from_sql(count)
    }
}

impl NicknameWriter for SqliteStore {
    fn set_nickname(&mut self, user: UserId, nickname: &Nickname) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE users SET nickname = ?2, nickname_key = ?3 WHERE id = ?1",
            params![id_to_sql(user)?, nickname.as_str(), nickname.key().as_str()],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::PublicKey;

    use super::*;
    use crate::auth::login::{UserLookup, UserWriter};

    fn nickname(text: &str) -> Nickname {
        Nickname::new(text).unwrap()
    }

    #[test]
    fn members_arrival_and_messages_are_read() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        assert_eq!(store.member_count().unwrap().get(), 0);
        let alice = store
            .create_user(
                &PublicKey::from_bytes([1; 32]),
                &nickname("alice"),
                Timestamp(42),
            )
            .unwrap()
            .id;
        assert_eq!(store.member_count().unwrap().get(), 1);
        assert_eq!(store.member_since(alice).unwrap(), Timestamp(42));
        store
            .connection
            .execute_batch(
                "INSERT INTO channels (id, name, kind, position) VALUES (1, 'général', 'text', 0);
                 INSERT INTO messages (channel_id, author_id, body, created_at)
                 VALUES (1, 1, 'un', 0), (1, 1, 'deux', 0);",
            )
            .unwrap();
        assert_eq!(store.message_count(alice).unwrap().get(), 2);
    }

    #[test]
    fn a_new_nickname_frees_the_old_one() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        let key = PublicKey::from_bytes([1; 32]);
        let user = store
            .create_user(&key, &nickname("bob"), Timestamp(1))
            .unwrap();
        store.set_nickname(user.id, &nickname("Robert")).unwrap();
        let found = store.user_by_nickname(&nickname("ROBERT").key()).unwrap();
        assert_eq!(found.map(|user| user.id), Some(user.id));
        assert!(
            store
                .user_by_nickname(&nickname("bob").key())
                .unwrap()
                .is_none()
        );
    }
}
