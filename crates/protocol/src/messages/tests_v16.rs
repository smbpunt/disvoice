//! Frames added by version 16 (V1.15, offline members and bans): their JSON
//! form, their order, their bounds and their heaviest page.

use serde_json::{Value, json};

use crate::messages::tests_v14::{read_client, read_server};
use crate::types::tests_v14::{accepts, assert_json, without};
use crate::*;

#[test]
fn constants_of_version_sixteen() {
    assert_eq!(MEMBER_PAGE_SIZE, 50, "F584");
}

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn key(byte: u8) -> PublicKey {
    PublicKey::from_bytes([byte; 32])
}

fn query(text: &str) -> Option<MemberQuery> {
    Some(MemberQuery::new(text).unwrap())
}

/// Checks the JSON of a request; each field is required, even `null`.
fn assert_request(request: MemberRequest, mut expected: Value) {
    let message = ClientMessage::Members(request);
    let fields: Vec<String> = expected.as_object().unwrap().keys().cloned().collect();
    expected["request_id"] = json!(1);
    let sent = ClientFrame {
        request_id: RequestId(1),
        message: message.clone(),
    };
    assert_eq!(serde_json::to_value(&sent).unwrap(), expected);
    assert_eq!(read_client(expected.clone()).unwrap(), message);
    for field in fields {
        assert!(read_client(without(&expected, &field)).is_err(), "{field}");
    }
}

/// Same for a message of the server.
fn assert_event(event: MemberEvent, expected: Value) {
    assert_json(ServerMessage::Members(event), expected.clone());
    for field in expected.as_object().unwrap().keys() {
        assert!(read_server(without(&expected, field)).is_err(), "{field}");
    }
}

#[test]
fn a_page_is_asked_from_the_last_row_received() {
    let kind = "fetch_offline_members";
    let first = MemberRequest::FetchOfflineMembers {
        query: None,
        filter: MemberFilter::Everyone,
        after: None,
    };
    assert_request(
        first,
        json!({"type": kind, "query": null, "filter": {"kind": "everyone"}, "after": null}),
    );
    for last_seen in [Some(Timestamp(9)), None] {
        let next = MemberRequest::FetchOfflineMembers {
            query: query("bo"),
            filter: MemberFilter::Visitors,
            after: Some(OfflineCursor {
                last_seen,
                user_id: user(4),
            }),
        };
        let after = json!({"last_seen": last_seen, "user_id": 4});
        assert_request(
            next,
            json!({"type": kind, "query": "bo", "filter": {"kind": "visitors"}, "after": after}),
        );
        assert!(!accepts::<OfflineCursor>(without(&after, "last_seen")));
    }
    let bans = MemberRequest::FetchBans {
        query: None,
        after: Some(BanCursor {
            banned_at: Timestamp(9),
            public_key: key(0xab),
        }),
    };
    let after = json!({"banned_at": 9, "public_key": "ab".repeat(32)});
    assert_request(
        bans,
        json!({"type": "fetch_bans", "query": null, "after": after}),
    );
    for wrong in ["", "  ", "a\nb", &"a".repeat(33)] {
        let frame = json!({"request_id": 1, "type": "fetch_bans", "query": wrong, "after": null});
        assert!(read_client(frame).is_err(), "{wrong:?}");
    }
}

fn offline(id: u64, last_seen: Option<i64>) -> OfflineMember {
    OfflineMember {
        user_id: user(id),
        nickname: Nickname::new("bob").unwrap(),
        avatar: None,
        standing: crate::types::tests_v17::member(),
        last_seen: last_seen.map(Timestamp),
    }
}

fn ban(byte: u8, banned_at: i64, member: Option<BannedMember>) -> Ban {
    Ban {
        public_key: key(byte),
        member,
        banned_at: Timestamp(banned_at),
        expiry: BanExpiry::Permanent,
    }
}

#[test]
fn the_offline_members_have_this_shape() {
    let written = |id: u64, last_seen: Value| {
        json!({"user_id": id, "nickname": "bob", "avatar": null, "roles": [4], "protections": [],
               "last_seen": last_seen})
    };
    let members = vec![offline(4, Some(9)), offline(2, None)];
    let event = MemberEvent::OfflineMembers {
        request_id: RequestId(7),
        members: OfflineMembers::new(members).unwrap(),
        total: MemberCount::new(60).unwrap(),
        state: HistoryState::More,
    };
    let rows = json!([written(4, json!(9)), written(2, Value::Null)]);
    let expected = json!({"type": "offline_members", "request_id": 7, "members": rows,
                          "total": 60, "state": "more"});
    assert_event(event, expected);
    for field in ["avatar", "last_seen", "roles", "protections"] {
        let row = without(&written(4, json!(9)), field);
        assert!(!accepts::<OfflineMember>(row), "{field}");
    }
}

#[test]
fn the_bans_have_this_shape() {
    let bob = BannedMember {
        user_id: user(4),
        nickname: Nickname::new("bob").unwrap(),
        avatar: None,
    };
    let temporary = Ban {
        expiry: BanExpiry::Until { at: Timestamp(99) },
        ..ban(0xab, 9, Some(bob))
    };
    let event = MemberEvent::Bans {
        request_id: RequestId(7),
        bans: BanPage::new(vec![temporary, ban(0xcd, 5, None)]).unwrap(),
        total: MemberCount::new(2).unwrap(),
        state: HistoryState::Complete,
    };
    let known = json!({"public_key": "ab".repeat(32),
                       "member": {"user_id": 4, "nickname": "bob", "avatar": null},
                       "banned_at": 9, "expiry": {"kind": "until", "at": 99}});
    let never_came = json!({"public_key": "cd".repeat(32), "member": null, "banned_at": 5,
                            "expiry": {"kind": "permanent"}});
    for field in ["public_key", "member", "banned_at", "expiry"] {
        assert!(!accepts::<Ban>(without(&never_came, field)), "{field}");
    }
    let expected = json!({"type": "bans", "request_id": 7, "bans": [known, never_came],
                          "total": 2, "state": "complete"});
    assert_event(event, expected);
}

/// F586: nothing in it could tell an invisible member from an offline one.
#[test]
fn the_announcement_has_no_content() {
    assert_event(
        MemberEvent::MembersChanged,
        json!({"type": "members_changed"}),
    );
}

/// F584: the last one gone first, those without a date last, by identifier;
/// the most recent ban first. A page in another order, with a row twice or
/// too long is refused.
#[test]
fn pages_are_in_the_order_of_the_list() {
    let sorted = [
        offline(5, Some(9)),
        offline(1, Some(7)),
        offline(3, Some(7)),
        offline(2, None),
        offline(4, None),
    ];
    let mut shuffled = [3, 1, 4, 0, 2].map(|rank: usize| sorted[rank].clone());
    shuffled.sort_by_key(OfflineMember::cursor);
    assert_eq!(shuffled, sorted);
    assert!(OfflineMembers::new(sorted.to_vec()).is_ok());
    let [first, second, ..] = sorted;
    assert!(OfflineMembers::new(vec![second, first.clone()]).is_err());
    assert!(OfflineMembers::new(vec![first.clone(), first]).is_err());

    let bans = vec![ban(9, 5, None), ban(1, 3, None), ban(2, 3, None)];
    assert!(BanPage::new(bans.clone()).is_ok());
    assert!(BanPage::new(bans.into_iter().rev().collect()).is_err());

    let page = |count: u64| OfflineMembers::new((1..=count).map(|id| offline(id, None)).collect());
    assert!(page(0).is_ok());
    assert!(page(50).is_ok());
    assert!(page(51).is_err());
}

/// The heaviest nickname and picture: what JSON writes the longest among
/// what they accept.
fn heaviest_names() -> (Nickname, Option<AvatarId>) {
    let nickname = Nickname::new("😀".repeat(MAX_NICKNAME_CHARS)).unwrap();
    let avatar = AvatarId::new("a".repeat(MAX_AVATAR_ID_CHARS)).unwrap();
    (nickname, Some(avatar))
}

/// Someone with every role of a server that has as many as it can: 50, whose
/// identifiers were reached by creating 1,000 of them.
fn heaviest_standing() -> Standing {
    let ids: Vec<u64> = (951..=1000).collect();
    let all = [
        Protection::Admin,
        Protection::ManageMembers,
        Protection::GiveRoles,
    ];
    crate::types::tests_v17::standing(&ids, &all)
}

/// Size of the heaviest page of both answers, under the limit of a page.
#[test]
fn the_heaviest_pages_fit() {
    let (nickname, avatar) = heaviest_names();
    let total = MemberCount::new(u64::from(u32::MAX)).unwrap();
    let request_id = RequestId(u32::MAX);
    let ids = (0..50).map(|rank| user(u64::MAX - 49 + rank));
    let members = ids.clone().map(|user_id| OfflineMember {
        user_id,
        nickname: nickname.clone(),
        avatar: avatar.clone(),
        standing: heaviest_standing(),
        last_seen: Some(Timestamp(i64::MIN)),
    });
    let members = MemberEvent::OfflineMembers {
        request_id,
        members: OfflineMembers::new(members.collect()).unwrap(),
        total,
        state: HistoryState::Complete,
    };
    let bans = ids.zip(0..).map(|(user_id, byte)| Ban {
        public_key: key(byte),
        member: Some(BannedMember {
            user_id,
            nickname: nickname.clone(),
            avatar: avatar.clone(),
        }),
        banned_at: Timestamp(i64::MIN),
        expiry: BanExpiry::Until {
            at: Timestamp(i64::MIN),
        },
    });
    let bans = MemberEvent::Bans {
        request_id,
        bans: BanPage::new(bans.collect()).unwrap(),
        total,
        state: HistoryState::Complete,
    };
    for event in [members, bans] {
        let message = ServerMessage::Members(event);
        let size = serde_json::to_string(&message).unwrap().len();
        println!("heaviest page: {size} bytes");
        assert!(size <= MAX_PAGE_BYTES, "{size} bytes");
        assert!(size > MAX_PAGE_BYTES / 4, "{size} bytes: not the heaviest");
    }
}
