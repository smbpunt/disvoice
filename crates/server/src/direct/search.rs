//! `search_members` (F321): a member of the server by nickname, connected
//! or not, to start a conversation. The match is the rule of F221, or a
//! prefix of the folded nickname when the query has no word of two
//! characters; presence plays no part, so that an invisible member is found
//! like an offline one.

use disvoice_protocol::{
    ConversationKind, DirectEvent, ErrorCode, MEMBER_SEARCH_SIZE, MemberMatch, MemberMatches,
    MemberQuery, RequestId, Role, UserId,
};
use disvoice_text::{Query, fold};

use super::store::MemberRow;
use super::{current_role, features, run, send_to};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::direct::{self, Target};

/// Does `nickname` answer `query` (F221, F321)?
pub(super) fn answers(query: &str, nickname: &str) -> bool {
    let words = Query::new(query);
    if words.is_empty() {
        fold(nickname).starts_with(fold(query.trim()).as_str())
    } else {
        words.matches(nickname)
    }
}

/// The 25 first members of `rows` (by nickname) that `requester`, of role
/// `role`, finds with `query`: neither themselves nor the banned.
fn matches(
    rows: Vec<MemberRow>,
    query: &str,
    (requester, role): (UserId, Role),
) -> Vec<MemberMatch> {
    rows.into_iter()
        .filter(|row| direct::can_find(requester, row.user_id, row.banned))
        .filter(|row| answers(query, row.nickname.as_str()))
        .take(MEMBER_SEARCH_SIZE)
        .map(|row| {
            let target = Target {
                banned: row.banned,
                blocks_requester: false,
                refuses: row.refuses,
            };
            MemberMatch {
                direct: direct::availability(target, row.written, role),
                user_id: row.user_id,
                nickname: row.nickname,
                avatar: row.avatar,
            }
        })
        .collect()
}

/// `search_members`: direct messages disabled, `direct_messages_disabled`;
/// otherwise `members`, to the requester alone, after the `ack`.
pub(super) async fn search(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    query: MemberQuery,
) -> Result<(), ErrorCode> {
    let requester = caller.user_id;
    let role = current_role(context, caller).await?;
    let now = context.clock.now();
    let rows = run(context, move |db| {
        direct::enabled(features(db)?, ConversationKind::Direct)?;
        Ok(db.members_for(requester, now)?)
    })
    .await?;
    let found = matches(rows, query.as_str(), (requester, role));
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
            written: false,
        }
    }

    /// F221, F321: words by their start, case and accents ignored; one
    /// character searches the start of the nickname.
    #[test]
    fn a_nickname_answers_by_words_or_by_its_start() {
        assert!(answers("eli", "Éliane"));
        assert!(answers("dupont mar", "Marie Dupont"));
        assert!(!answers("ian", "Éliane"));
        assert!(answers("é", "Éliane"));
        assert!(answers("e", "éliane"));
        assert!(!answers("l", "Éliane"));
    }

    /// F321: neither the requester nor the banned; 25 at most.
    #[test]
    fn neither_oneself_nor_the_banned_and_25_at_most() {
        let me = UserId::new(1).unwrap();
        let mut rows = vec![row(1, "anna", false), row(2, "anne", true)];
        rows.extend((3..40).map(|id| row(id, &format!("an{id}"), false)));
        let found = matches(rows, "an", (me, Role::Member));
        assert_eq!(found.len(), MEMBER_SEARCH_SIZE);
        assert!(found.iter().all(|m| m.user_id.get() >= 3));
        assert!(
            found
                .iter()
                .all(|m| m.direct == DirectAvailability::Available)
        );
    }
}
