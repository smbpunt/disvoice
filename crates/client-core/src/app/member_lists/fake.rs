//! What a server knows of its members, and its pages, for the tests of the
//! lists: cut and searched as the real one does.

use crate::state::Role;
use disvoice_protocol::{
    Ban, BanExpiry, BanPage, BannedMember, HistoryState, MEMBER_PAGE_SIZE, MemberCount,
    MemberEvent, MemberFilter, MemberQuery, MemberRequest, Nickname, OfflineMember, OfflineMembers,
    PublicKey, RequestId, Timestamp, UserId,
};
use disvoice_text::matches_nickname;

/// The members gone and the bans, in any order.
#[derive(Debug, Default)]
pub(crate) struct Server {
    pub(crate) offline: Vec<OfflineMember>,
    pub(crate) bans: Vec<Ban>,
}

/// Member `user`, « m{user} », gone at this minute.
pub(crate) fn gone(user: u64, minute: u64) -> OfflineMember {
    OfflineMember {
        user_id: UserId::new(user).unwrap(),
        nickname: Nickname::new(format!("m{user}")).unwrap(),
        avatar: None,
        standing: crate::state::role::fixtures::standing(Role::Member),
        last_seen: Some(at(minute)),
    }
}

/// Member `user`, « m{user} », banned at this minute.
pub(crate) fn banned(user: u64, minute: u64, expiry: BanExpiry) -> Ban {
    Ban {
        public_key: PublicKey::from_bytes([u8::try_from(user).unwrap(); 32]),
        member: Some(BannedMember {
            user_id: UserId::new(user).unwrap(),
            nickname: Nickname::new(format!("m{user}")).unwrap(),
            avatar: None,
        }),
        banned_at: at(minute),
        expiry,
    }
}

fn in_filter(filter: MemberFilter, row: &OfflineMember) -> bool {
    match filter {
        MemberFilter::Everyone => true,
        MemberFilter::Visitors => {
            let visitor = crate::state::role::fixtures::role_id(Role::Member);
            row.standing.roles.as_slice().contains(&visitor)
        }
        MemberFilter::Role { role_id } => row.standing.roles.as_slice().contains(&role_id),
    }
}

fn at(minute: u64) -> Timestamp {
    Timestamp(i64::try_from(minute).unwrap() * 60_000)
}

impl Server {
    pub(crate) fn reply(&self, request: &MemberRequest) -> MemberEvent {
        let request_id = RequestId(1);
        let named = |query: &Option<MemberQuery>, nickname: &Nickname| {
            let query = query.as_ref();
            query.is_none_or(|query| matches_nickname(query.as_str(), nickname.as_str()))
        };
        match request {
            MemberRequest::FetchOfflineMembers {
                query,
                filter,
                after,
            } => {
                let found = self
                    .offline
                    .iter()
                    .filter(|row| named(query, &row.nickname))
                    .filter(|row| in_filter(*filter, row));
                let (rows, total, state) = cut(found, OfflineMember::cursor, after.as_ref());
                MemberEvent::OfflineMembers {
                    request_id,
                    members: OfflineMembers::new(rows).unwrap(),
                    total,
                    state,
                }
            }
            MemberRequest::FetchBans { query, after } => {
                let found = self.bans.iter().filter(|ban| match (&ban.member, query) {
                    (Some(member), query) => named(query, &member.nickname),
                    (None, Some(query)) => ban.public_key.to_hex().starts_with(query.as_str()),
                    (None, None) => true,
                });
                let (rows, total, state) = cut(found, Ban::cursor, after.as_ref());
                MemberEvent::Bans {
                    request_id,
                    bans: BanPage::new(rows).unwrap(),
                    total,
                    state,
                }
            }
        }
    }
}

/// The page after a place.
fn cut<'a, R: Clone + 'a, C: Ord>(
    found: impl Iterator<Item = &'a R>,
    place: impl Fn(&R) -> C,
    after: Option<&C>,
) -> (Vec<R>, MemberCount, HistoryState) {
    let mut rows: Vec<R> = found.cloned().collect();
    let total = MemberCount::new(rows.len() as u64).unwrap();
    rows.retain(|row| after.is_none_or(|after| place(row) > *after));
    rows.sort_by_key(&place);
    let state = if rows.len() > MEMBER_PAGE_SIZE {
        HistoryState::More
    } else {
        HistoryState::Complete
    };
    rows.truncate(MEMBER_PAGE_SIZE);
    (rows, total, state)
}
