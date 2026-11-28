//! Utilisateurs et bannissements.

use disvoice_protocol::{BanExpiry, Nickname, NicknameKey, PublicKey, Role, Timestamp, UserId};
use rusqlite::{OptionalExtension, params};

use super::{SqliteStore, decode, id_from_sql, id_to_sql};
use crate::auth::login::{BanLookup, UserLookup, UserRecord, UserWriter};
use crate::rights::HistoryFloor;
use crate::storage::StoreError;

/// Rôle tel qu'écrit dans la colonne `users.role`.
pub(super) fn role_to_sql(role: Role) -> &'static str {
    match role {
        Role::Member => "member",
        Role::Admin => "admin",
    }
}

fn role_from_sql(text: &str) -> Result<Role, StoreError> {
    match text {
        "member" => Ok(Role::Member),
        "admin" => Ok(Role::Admin),
        other => Err(StoreError::Corrupt(format!("rôle inconnu : {other}"))),
    }
}

type UserRow = (i64, Vec<u8>, String, String, i64);

fn user_from_row((id, key, nickname, role, floor): UserRow) -> Result<UserRecord, StoreError> {
    let key: [u8; 32] = decode(
        key.try_into()
            .map_err(|_| "clé publique de taille invalide"),
    )?;
    Ok(UserRecord {
        id: id_from_sql(id)?,
        public_key: PublicKey::from_bytes(key),
        nickname: decode(Nickname::new(nickname))?,
        role: role_from_sql(&role)?,
        history_floor: HistoryFloor::new(decode(u64::try_from(floor))?),
    })
}

impl SqliteStore {
    pub(super) fn user_where(
        &self,
        condition: &str,
        value: &dyn rusqlite::ToSql,
    ) -> Result<Option<UserRecord>, StoreError> {
        let sql = format!(
            "SELECT id, public_key, nickname, role, history_floor FROM users WHERE {condition}"
        );
        let row: Option<UserRow> = self
            .connection
            .query_row(&sql, [value], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .optional()?;
        row.map(user_from_row).transpose()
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
        // Plancher d'historique : le dernier message existant à la création.
        let (id, floor): (i64, i64) = self.connection.query_row(
            "INSERT INTO users (public_key, nickname, nickname_key, role, created_at, last_seen_at,
                                history_floor)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, (SELECT COALESCE(MAX(id), 0) FROM messages))
             RETURNING id, history_floor",
            params![
                key.as_bytes().as_slice(),
                nickname.as_str(),
                nickname.key().as_str(),
                role_to_sql(Role::Member),
                now.0
            ],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok(UserRecord {
            id: id_from_sql(id)?,
            public_key: *key,
            nickname: nickname.clone(),
            role: Role::Member,
            history_floor: HistoryFloor::new(decode(u64::try_from(floor))?),
        })
    }

    fn record_login(
        &mut self,
        user: UserId,
        nickname: &Nickname,
        now: Timestamp,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE users SET nickname = ?2, nickname_key = ?3, last_seen_at = ?4 WHERE id = ?1",
            params![
                id_to_sql(user)?,
                nickname.as_str(),
                nickname.key().as_str(),
                now.0
            ],
        )?;
        Ok(())
    }
}

impl BanLookup for SqliteStore {
    fn ban_of(&self, user: UserId) -> Result<Option<BanExpiry>, StoreError> {
        let expires: Option<Option<i64>> = self
            .connection
            .query_row(
                "SELECT expires_at FROM bans WHERE user_id = ?1",
                [id_to_sql(user)?],
                |row| row.get(0),
            )
            .optional()?;
        Ok(expires.map(|expires| match expires {
            None => BanExpiry::Permanent,
            Some(at) => BanExpiry::Until { at: Timestamp(at) },
        }))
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

    #[test]
    fn record_login_updates_nickname() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        let key = PublicKey::from_bytes([1; 32]);
        let user = store
            .create_user(&key, &nickname("bob"), Timestamp(1))
            .unwrap();
        store
            .record_login(user.id, &nickname("robert"), Timestamp(2))
            .unwrap();
        assert_eq!(
            store.user_by_key(&key).unwrap().unwrap().nickname,
            nickname("robert")
        );
        assert!(
            store
                .user_by_nickname(&nickname("bob").key())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn bans_are_read_back() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        let alice = store
            .create_user(
                &PublicKey::from_bytes([1; 32]),
                &nickname("alice"),
                Timestamp(1),
            )
            .unwrap();
        let bob = store
            .create_user(
                &PublicKey::from_bytes([2; 32]),
                &nickname("bob"),
                Timestamp(1),
            )
            .unwrap();
        assert_eq!(store.ban_of(alice.id).unwrap(), None);
        let insert = "INSERT INTO bans (user_id, created_at, expires_at) VALUES (?1, 0, ?2)";
        store
            .connection
            .execute(insert, params![id_to_sql(alice.id).unwrap(), None::<i64>])
            .unwrap();
        store
            .connection
            .execute(insert, params![id_to_sql(bob.id).unwrap(), Some(99)])
            .unwrap();
        assert_eq!(store.ban_of(alice.id).unwrap(), Some(BanExpiry::Permanent));
        assert_eq!(
            store.ban_of(bob.id).unwrap(),
            Some(BanExpiry::Until { at: Timestamp(99) })
        );
    }
}
