//! `fetch_offline_members` (F584): every member but those the requester sees
//! connected, themselves and the banned; the visitors alone, or those who have a
//! role, if asked for (F615, F616). An invisible member needs no rule of their
//! own: whoever is not seen connected is here. Whoever does not see the members
//! lists the staff alone, and counts nobody else (X204).

use std::collections::HashSet;

use disvoice_protocol::{
    BanExpiry, ErrorCode, MemberEvent, MemberFilter, MemberQuery, OfflineCursor, OfflineMember,
    OfflineMembers, RequestId, Timestamp, UserId,
};
use disvoice_text::matches_nickname;

use super::page::page;
use crate::net::{Context, internal};
use crate::rights::{Met, Powers, acquaintance};
use crate::roles::RolesReader;

/// Member of the server, as the database knows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KnownMember {
    /// The member, as whoever does not see them connected reads them.
    pub(crate) member: OfflineMember,
    /// End of their last ban, active or not.
    pub(crate) ban: Option<BanExpiry>,
}

/// The page of `offline_members` that `requester` asks for.
pub(super) async fn fetch(
    context: &Context,
    requester: UserId,
    request_id: RequestId,
    (query, filter): (Option<MemberQuery>, MemberFilter),
    after: Option<OfflineCursor>,
) -> Result<MemberEvent, ErrorCode> {
    let known = context
        .run(move |store| {
            let mut known = store.known_members()?;
            let roles = store.roles_now()?;
            let reader = (requester, store.powers_now(requester)?);
            known.retain(|known| {
                let member = known.member.user_id;
                let rank = roles.powers_of(member).unwrap_or(Powers::NONE);
                acquaintance(reader, (member, rank), Met::NOWHERE).is_known()
            });
            match filter {
                MemberFilter::Everyone => {}
                MemberFilter::Visitors => {
                    known.retain(|known| roles.is_visitor(known.member.user_id));
                }
                MemberFilter::Role { role_id } => {
                    roles.role(role_id).ok_or(ErrorCode::NotFound)?;
                    known.retain(|known| roles.holds(known.member.user_id, role_id));
                }
            }
            Ok::<_, ErrorCode>(known)
        })
        .await?;
    // After the database: someone who connects meanwhile is not listed.
    let seen = context.hub.users_for(requester).await.map_err(internal)?;
    let mut connected: HashSet<UserId> = seen.iter().map(|user| user.user_id).collect();
    connected.insert(requester);
    let now = context.clock.now();
    let found = offline(known, &connected, query.as_ref(), now);
    let page = page(found, OfflineMember::cursor, after).map_err(internal)?;
    Ok(MemberEvent::OfflineMembers {
        request_id,
        members: OfflineMembers::new(page.rows).map_err(internal)?,
        total: page.total,
        state: page.state,
    })
}

/// Those of `known` who are neither `connected` nor banned at `now`, and
/// answer `query`.
fn offline(
    known: Vec<KnownMember>,
    connected: &HashSet<UserId>,
    query: Option<&MemberQuery>,
    now: Timestamp,
) -> Vec<OfflineMember> {
    let listed = |known: &KnownMember| {
        let member = &known.member;
        !connected.contains(&member.user_id)
            && !known.ban.is_some_and(|expiry| expiry.is_active_at(now))
            && query.is_none_or(|q| matches_nickname(q.as_str(), member.nickname.as_str()))
    };
    let listed = known.into_iter().filter(listed);
    listed.map(|known| known.member).collect()
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::Nickname;

    use super::*;
    use crate::rights::fixtures::{Rank, standing_of};

    fn known(id: u64, nickname: &str, ban: Option<BanExpiry>) -> KnownMember {
        KnownMember {
            member: OfflineMember {
                user_id: UserId::new(id).unwrap(),
                nickname: Nickname::new(nickname).unwrap(),
                avatar: None,
                standing: standing_of(Rank::Member),
                last_seen: None,
            },
            ban,
        }
    }

    fn listed(query: Option<&str>, now: i64) -> Vec<u64> {
        let until = BanExpiry::Until { at: Timestamp(10) };
        let everyone = vec![
            known(1, "Zoé", None),
            known(2, "Éliane", None),
            known(3, "Jean Élie", Some(until)),
            known(4, "elisa", Some(BanExpiry::Permanent)),
            known(5, "elio", None),
        ];
        let connected = HashSet::from([UserId::new(5).unwrap()]);
        let query = query.map(|text| MemberQuery::new(text).unwrap());
        let found = offline(everyone, &connected, query.as_ref(), Timestamp(now));
        found.iter().map(|m| m.user_id.get()).collect()
    }

    /// F584: a member is in one group only; an expired ban is over.
    #[test]
    fn neither_the_connected_nor_the_banned() {
        assert_eq!(listed(None, 9), [1, 2]);
        assert_eq!(listed(None, 10), [1, 2, 3]);
    }

    /// F321: words by their start, or the start of the nickname.
    #[test]
    fn a_search_follows_the_rule_of_the_nicknames() {
        assert_eq!(listed(Some("ELI"), 10), [2, 3]);
        assert_eq!(listed(Some("e"), 10), [2]);
        assert!(listed(Some("lia"), 10).is_empty());
    }
}
