//! `fetch_bans` (F584): the active bans, of a member or of an identity that
//! never came, whose key is all that is known.

use disvoice_protocol::{Ban, BanCursor, BanPage, ErrorCode, MemberEvent, MemberQuery, RequestId};
use disvoice_text::matches_nickname;

use super::page::page;
use crate::net::{Context, internal};

/// The page of `bans` asked for.
pub(super) async fn fetch(
    context: &Context,
    request_id: RequestId,
    (query, after): (Option<MemberQuery>, Option<BanCursor>),
) -> Result<MemberEvent, ErrorCode> {
    let mut found = context
        .database
        .call(|store| store.known_bans())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    let now = context.clock.now();
    found.retain(|ban| {
        ban.expiry.is_active_at(now) && query.as_ref().is_none_or(|q| answers(q.as_str(), ban))
    });
    let page = page(found, Ban::cursor, after).map_err(internal)?;
    Ok(MemberEvent::Bans {
        request_id,
        bans: BanPage::new(page.rows).map_err(internal)?,
        total: page.total,
        state: page.state,
    })
}

/// Does this ban answer `query`? By the nickname of the member; by the start
/// of the key when nobody is known behind it, since it is what is shown.
fn answers(query: &str, ban: &Ban) -> bool {
    match &ban.member {
        Some(member) => matches_nickname(query, member.nickname.as_str()),
        None => {
            let start = query.trim().to_ascii_lowercase();
            ban.public_key.to_hex().starts_with(&start)
        }
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{BanExpiry, BannedMember, Nickname, PublicKey, Timestamp, UserId};

    use super::*;

    fn ban(member: Option<&str>) -> Ban {
        Ban {
            public_key: PublicKey::from_bytes([0xab; 32]),
            member: member.map(|nickname| BannedMember {
                user_id: UserId::new(1).unwrap(),
                nickname: Nickname::new(nickname).unwrap(),
                avatar: None,
            }),
            banned_at: Timestamp(1),
            expiry: BanExpiry::Permanent,
        }
    }

    #[test]
    fn a_ban_is_found_by_what_is_shown_of_it() {
        let (known, unknown) = (ban(Some("Éliane")), ban(None));
        assert!(answers("eli", &known));
        assert!(!answers("abab", &known), "the key is not shown");
        for start in ["a", "abab", " ABab "] {
            assert!(answers(start, &unknown), "{start}");
        }
        assert!(!answers("ba", &unknown));
        assert!(!answers("eli", &unknown));
    }
}
