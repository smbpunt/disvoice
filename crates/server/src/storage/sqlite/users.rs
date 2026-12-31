//! Users, role read from the admin keys, bans by key.

use disvoice_protocol::{BanExpiry, Nickname, NicknameKey, PublicKey, Role, Timestamp, UserId};
use rusqlite::{OptionalExtension, params};

use super::{RightsTouch, SqliteStore, decode, id_from_sql, id_to_sql};
use crate::auth::login::{BanLookup, RoleLookup, UserLookup, UserRecord, UserWriter};
use crate::rights::HistoryFloor;
use crate::storage::StoreError;

type UserRow = (i64, Vec<u8>, String, i64);

/// Public key as read from the database.
pub(super) fn key_from_sql(bytes: Vec<u8>) -> Result<PublicKey, StoreError> {
    let bytes: [u8; 32] = decode(bytes.try_into().map_err(|_| "public key of invalid size"))?;
    Ok(PublicKey::from_bytes(bytes))
}

/// End of a ban as in the database: `None` for a permanent ban.
pub(super) fn expiry_from_sql(expires_at: Option<i64>) -> BanExpiry {
    match expires_at {
        None => BanExpiry::Permanent,
        Some(at) => BanExpiry::Until { at: Timestamp(at) },
    }
}

fn user_from_row((id, key, nickname, floor): UserRow) -> Result<UserRecord, StoreError> {
    Ok(UserRecord {
        id: id_from_sql(id)?,
        public_key: key_from_sql(key)?,
        nickname: decode(Nickname::new(nickname))?,
        history_floor: HistoryFloor::new(decode(u64::try_from(floor))?),
    })
}

impl SqliteStore {
    pub(super) fn user_where(
        &self,
        condition: &str,
        value: &dyn rusqlite::ToSql,
    ) -> Result<Option<UserRecord>, StoreError> {
        let sql =
            format!("SELECT id, public_key, nickname, history_floor FROM users WHERE {condition}");
        let row: Option<UserRow> = self
            .connection
            .query_row(&sql, [value], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .optional()?;
        row.map(user_from_row).transpose()
    }

    /// Last seen date of each user, by identifier.
    #[cfg(test)]
    pub(crate) fn last_seen_dates(&self) -> Vec<Option<i64>> {
        let read = "SELECT last_seen_at FROM users ORDER BY id";
        let mut statement = self.connection.prepare(read).unwrap();
        let dates = statement.query_map([], |row| row.get(0)).unwrap();
        dates.collect::<rusqlite::Result<_>>().unwrap()
    }
}

impl UserLookup for SqliteStore {
    fn user_by_key(&self, key: &PublicKey) -> Result<Option<UserRecord>, StoreError> {
        self.user_where("public_key = ?1", &key.as_bytes().as_slice())
    }

    fn user_by_nickname(&self, key: &NicknameKey) -> Result<Option<UserRecord>, StoreError> {
        self.user_where("nickname_key = ?1", &key.as_str())
    }
}

impl UserWriter for SqliteStore {
    fn create_user(
        &mut self,
        key: &PublicKey,
        nickname: &Nickname,
        now: Timestamp,
    ) -> Result<UserRecord, StoreError> {
        // History floor: the last existing message at creation.
        let (id, floor): (i64, i64) = self.connection.query_row(
            "INSERT INTO users (public_key, nickname, nickname_key, created_at, last_seen_at,
                                history_floor)
             VALUES (?1, ?2, ?3, ?4, ?4, (SELECT COALESCE(MAX(id), 0) FROM messages))
             RETURNING id, history_floor",
            params![
                key.as_bytes().as_slice(),
                nickname.as_str(),
                nickname.key().as_str(),
                now.0
            ],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        // A newcomer has the rights of everyone from now on, not before.
        self.rights = RightsTouch::Touched;
        Ok(UserRecord {
            id: id_from_sql(id)?,
            public_key: *key,
            nickname: nickname.clone(),
            history_floor: HistoryFloor::new(decode(u64::try_from(floor))?),
        })
    }

    fn record_last_seen(&mut self, user: UserId, at: Timestamp) -> Result<(), StoreError> {
        self.connection
            .prepare_cached("UPDATE users SET last_seen_at = ?2 WHERE id = ?1")?
            .execute(params![id_to_sql(user)?, at.0])?;
        Ok(())
    }
}

impl RoleLookup for SqliteStore {
    fn role_of_key(&self, key: &PublicKey) -> Result<Role, StoreError> {
        let listed: bool = self.connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM admin_keys WHERE public_key = ?1)",
            [key.as_bytes().as_slice()],
            |row| row.get(0),
        )?;
        Ok(super::role_from_sql(listed))
    }
}

impl BanLookup for SqliteStore {
    fn ban_of(&self, key: &PublicKey) -> Result<Option<BanExpiry>, StoreError> {
        let expires: Option<Option<i64>> = self
            .connection
            .query_row(
                "SELECT expires_at FROM bans WHERE public_key = ?1",
                [key.as_bytes().as_slice()],
                |row| row.get(0),
            )
            .optional()?;
        Ok(expires.map(expiry_from_sql))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nickname(text: &str) -> Nickname {
        Nickname::new(text).unwrap()
    }

    #[test]
    fn users_are_found_by_key_and_case_insensitive_nickname() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        let key = PublicKey::from_bytes([1; 32]);
        let created = store
            .create_user(&key, &nickname("Alice"), Timestamp(1))
            .unwrap();
        assert_eq!(store.user_by_key(&key).unwrap(), Some(created.clone()));
        let by_name = store.user_by_nickname(&nickname("ALICE").key()).unwrap();
        assert_eq!(by_name, Some(created));
        assert!(
            store
                .user_by_key(&PublicKey::from_bytes([2; 32]))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn nickname_uniqueness_is_enforced_by_the_schema() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        store
            .create_user(
                &PublicKey::from_bytes([1; 32]),
                &nickname("bob"),
                Timestamp(1),
            )
            .unwrap();
        let duplicate = store.create_user(
            &PublicKey::from_bytes([2; 32]),
            &nickname("BOB"),
            Timestamp(1),
        );
        assert!(duplicate.is_err());
    }

    /// F586: a user is last seen at their creation, then when noted; the
    /// nickname does not change (F279).
    #[test]
    fn last_seen_starts_at_the_creation_and_follows_what_is_noted() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        let key = PublicKey::from_bytes([1; 32]);
        let user = store
            .create_user(&key, &nickname("bob"), Timestamp(1))
            .unwrap();
        assert_eq!(store.last_seen_dates(), [Some(1)]);
        store.record_last_seen(user.id, Timestamp(2)).unwrap();
        assert_eq!(store.last_seen_dates(), [Some(2)]);
        assert_eq!(
            store.user_by_key(&key).unwrap().unwrap().nickname,
            nickname("bob")
        );
    }

    #[test]
    fn bans_are_read_back_by_key() {
        let store = SqliteStore::open_in_memory().unwrap();
        let (alice, bob) = (
            PublicKey::from_bytes([1; 32]),
            PublicKey::from_bytes([2; 32]),
        );
        assert_eq!(store.ban_of(&alice).unwrap(), None);
        let insert = "INSERT INTO bans (public_key, created_at, expires_at) VALUES (?1, 0, ?2)";
        store
            .connection
            .execute(insert, params![alice.as_bytes().as_slice(), None::<i64>])
            .unwrap();
        store
            .connection
            .execute(insert, params![bob.as_bytes().as_slice(), Some(99)])
            .unwrap();
        assert_eq!(store.ban_of(&alice).unwrap(), Some(BanExpiry::Permanent));
        assert_eq!(
            store.ban_of(&bob).unwrap(),
            Some(BanExpiry::Until { at: Timestamp(99) })
        );
    }
}
