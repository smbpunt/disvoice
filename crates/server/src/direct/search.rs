//! `search_members` (F321): a member of the server by nickname, connected
//! or not, to start a conversation. The match is the rule of F221, or a
//! prefix of the folded nickname when the query has no word of two
//! characters; presence plays no part, so that an invisible member is found
//! like an offline one.

use disvoice_protocol::{
    ConversationKind, DirectEvent, ErrorCode, MEMBER_SEARCH_SIZE, MemberMatch, MemberMatches,
    MemberQuery, RequestId, UserId,
};
use disvoice_text::matches_nickname;

use super::store::MemberRow;
use super::{features, run, send_to};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::Powers;
use crate::rights::direct::{self, Target};

/// The 25 first members of `rows` (by nickname) that `requester`, of role
/// `role`, finds with `query`: neither themselves nor the banned.
fn matches(
    rows: Vec<MemberRow>,
    query: &str,
    (requester, powers): (UserId, Powers),
) -> Vec<MemberMatch> {
    rows.into_iter()
        .filter(|row| direct::can_find(requester, row.user_id, row.banned))
        .filter(|row| matches_nickname(query, row.nickname.as_str()))
        .take(MEMBER_SEARCH_SIZE)
        .map(|row| {
            let target = Target {
                banned: row.banned,
                blocks_requester: false,
                refuses: row.refuses,
            };
            MemberMatch {
                direct: direct::availability(target, powers),
                user_id: row.user_id,
                nickname: row.nickname,
                avatar: row.avatar,
            }
        })
        .collect()
}

/// `search_members`: someone who does not see the members, `forbidden`
/// (F602); direct messages disabled, `direct_messages_disabled`;
/// otherwise `members`, to the requester alone, after the `ack`.
pub(super) async fn search(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    query: MemberQuery,
) -> Result<(), ErrorCode> {
    let requester = caller.user_id;
    let now = context.clock.now();
    let (powers, rows) = run(context, move |db| {
        let powers = db.powers_now(requester)?;
        direct::may_converse(powers)?;
        direct::enabled(features(db)?, ConversationKind::Direct)?;
        Ok((powers, db.members_at(now)?))
    })
    .await?;
    let found = matches(rows, query.as_str(), (requester, powers));
    let members = MemberMatches::new(found).map_err(internal)?;
    let event = DirectEvent::Members {
        request_id,
        members,
    };
    send_to(context, requester, event).await
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{DirectAvailability, Nickname};

    use super::*;

    fn row(id: u64, nickname: &str, banned: bool) -> MemberRow {
        MemberRow {
            user_id: UserId::new(id).unwrap(),
            nickname: Nickname::new(nickname).unwrap(),
            avatar: None,
            banned,
            refuses: false,
        }
    }

    /// F321: neither the requester nor the banned; 25 at most.
    #[test]
    fn neither_oneself_nor_the_banned_and_25_at_most() {
        let me = UserId::new(1).unwrap();
        let mut rows = vec![row(1, "anna", false), row(2, "anne", true)];
        rows.extend((3..40).map(|id| row(id, &format!("an{id}"), false)));
        let found = matches(rows, "an", (me, Powers::member()));
        assert_eq!(found.len(), MEMBER_SEARCH_SIZE);
        assert!(found.iter().all(|m| m.user_id.get() >= 3));
        assert!(
            found
                .iter()
                .all(|m| m.direct == DirectAvailability::Available)
        );
    }
}
