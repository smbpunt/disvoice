//! Members and bans as the admins list them (F584): whole, the pages being
//! made by `members`.

use disvoice_protocol::{
    AvatarId, Ban, BanExpiry, BannedMember, Nickname, OfflineMember, Timestamp,
};

use super::users::{expiry_from_sql, key_from_sql};
use super::{SqliteStore, decode, id_from_sql};
use crate::members::KnownMember;
use crate::roles::RolesReader;
use crate::storage::StoreError;

/// Identifier, nickname and picture of a member.
type NameRow = (i64, String, Option<String>);

/// Every member: name, last seen, banned, end of ban.
const MEMBERS: &str = "SELECT u.id, u.nickname, u.avatar_id,
        u.last_seen_at, b.public_key IS NOT NULL, b.expires_at
     FROM users u LEFT JOIN bans b ON b.public_key = u.public_key";

/// Every ban, with the member of its key if there is one.
const BANS: &str = "SELECT b.public_key, b.created_at, b.expires_at,
        u.id, u.nickname, u.avatar_id
     FROM bans b LEFT JOIN users u ON u.public_key = b.public_key";

fn banned_member((id, nickname, avatar): NameRow) -> Result<BannedMember, StoreError> {
    Ok(BannedMember {
        user_id: id_from_sql(id)?,
        nickname: decode(Nickname::new(nickname))?,
        avatar: decode(avatar.map(AvatarId::new).transpose())?,
    })
}

impl SqliteStore {
    /// Every member, in no order, with their last ban, active or not.
    pub(crate) fn known_members(&self) -> Result<Vec<KnownMember>, StoreError> {
        let roles = self.roles_now()?;
        let mut statement = self.connection.prepare_cached(MEMBERS)?;
        let rows = statement.query_map([], |row| {
            let name: NameRow = (row.get(0)?, row.get(1)?, row.get(2)?);
            let last_seen: Option<i64> = row.get(3)?;
            let (banned, expires_at): (bool, Option<i64>) = (row.get(4)?, row.get(5)?);
            let ban: Option<BanExpiry> = banned.then(|| expiry_from_sql(expires_at));
            Ok((name, last_seen, ban))
        })?;
        rows.map(|row| {
            let (name, last_seen, ban) = row?;
            let BannedMember {
                user_id,
                nickname,
                avatar,
            } = banned_member(name)?;
            let standing = roles.standing_of(user_id);
            let standing = standing
                .ok_or_else(|| StoreError::Corrupt(format!("user {user_id} without a role")))?;
            let member = OfflineMember {
                user_id,
                nickname,
                avatar,
                standing,
                last_seen: last_seen.map(Timestamp),
            };
            Ok(KnownMember { member, ban })
        })
        .collect()
    }

    /// Every ban, active or not, in no order.
    pub(crate) fn known_bans(&self) -> Result<Vec<Ban>, StoreError> {
        let mut statement = self.connection.prepare_cached(BANS)?;
        let rows = statement.query_map([], |row| {
            let ban: (Vec<u8>, i64, Option<i64>) = (row.get(0)?, row.get(1)?, row.get(2)?);
            let id: Option<i64> = row.get(3)?;
            let name = |id| Ok::<NameRow, rusqlite::Error>((id, row.get(4)?, row.get(5)?));
            Ok((ban, id.map(name).transpose()?))
        })?;
        rows.map(|row| {
            let ((key, banned_at, expires_at), member) = row?;
            Ok(Ban {
                public_key: key_from_sql(key)?,
                member: member.map(banned_member).transpose()?,
                banned_at: Timestamp(banned_at),
                expiry: expiry_from_sql(expires_at),
            })
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{Protection, PublicKey, UserId};

    use super::*;
    use crate::auth::login::UserWriter;
    use crate::moderation::{AdminKeys, BanRecord, BanWriter};

    fn ban(key: u8, expiry: BanExpiry) -> BanRecord {
        BanRecord {
            public_key: PublicKey::from_bytes([key; 32]),
            banned_by: None,
            created_at: Timestamp(5),
            expiry,
        }
    }

    #[test]
    fn members_and_bans_are_joined_by_key() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        let mut create = |byte: u8, nickname: &str| -> UserId {
            let key = PublicKey::from_bytes([byte; 32]);
            let nickname = Nickname::new(nickname).unwrap();
            let user = store.create_user(&key, &nickname, Timestamp(1)).unwrap();
            user.id
        };
        let (alice, bob) = (create(1, "alice"), create(2, "bob"));
        let forget = "UPDATE users SET last_seen_at = NULL WHERE nickname = 'alice'";
        store.connection.execute(forget, []).unwrap();
        store
            .add_admin_key(&PublicKey::from_bytes([1; 32]), Timestamp(1))
            .unwrap();
        let until = BanExpiry::Until { at: Timestamp(9) };
        store.record_ban(&ban(2, until)).unwrap();
        store.record_ban(&ban(3, BanExpiry::Permanent)).unwrap();

        let mut members = store.known_members().unwrap();
        members.sort_by_key(|known| known.member.user_id);
        let read = members.iter().map(|known| {
            let member = &known.member;
            let admin = member.standing.has(Protection::Admin);
            (member.user_id, admin, member.last_seen, known.ban)
        });
        let expected = [
            (alice, true, None, None),
            (bob, false, Some(Timestamp(1)), Some(until)),
        ];
        assert_eq!(read.collect::<Vec<_>>(), expected);

        let mut bans = store.known_bans().unwrap();
        bans.sort_by_key(Ban::cursor);
        let read = bans.iter().map(|ban| {
            let member = ban.member.as_ref().map(|member| member.user_id);
            (member, ban.banned_at, ban.expiry)
        });
        let expected = [
            (Some(bob), Timestamp(5), until),
            (None, Timestamp(5), BanExpiry::Permanent),
        ];
        assert_eq!(read.collect::<Vec<_>>(), expected);
    }
}
