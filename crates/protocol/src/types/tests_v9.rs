//! Bounds of the types added by version 9 (V1.8): each one is tried just
//! inside and just outside, by construction and by deserialization.

use serde_json::{Value, json};

use crate::*;

mod shapes;

fn rejects<T: serde::de::DeserializeOwned + serde::Serialize>(value: Value) -> bool {
    !accepts::<T>(value)
}

/// Read, and holding nothing unknown to this version (F622).
fn accepts<T: serde::de::DeserializeOwned + serde::Serialize>(value: Value) -> bool {
    serde_json::from_value::<T>(value).is_ok_and(|read| only_known(read).is_ok())
}

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn users(ids: std::ops::RangeInclusive<u64>) -> Vec<UserId> {
    ids.map(user).collect()
}

fn ids_json(ids: std::ops::RangeInclusive<u64>) -> Value {
    json!(ids.collect::<Vec<_>>())
}

#[test]
fn conversation_name_bounds() {
    assert!(ConversationName::new("é".repeat(MAX_NAME_CHARS)).is_ok());
    assert!(ConversationName::new("é".repeat(MAX_NAME_CHARS + 1)).is_err());
    assert_eq!(
        ConversationName::new(""),
        Err(ValidationError::TooShort {
            field: "name",
            min: 1,
            actual: 0
        })
    );
    assert!(ConversationName::new("x").is_ok());
    assert!(ConversationName::new(" bord").is_err());
    assert!(ConversationName::new("bord ").is_err());
    assert!(ConversationName::new("deux\nlignes").is_err());
    for refused in [
        '\u{2028}', '\u{2029}', '\u{202A}', '\u{202E}', '\u{2066}', '\u{2069}',
    ] {
        assert_eq!(
            ConversationName::new(format!("a{refused}b")),
            Err(ValidationError::ForbiddenCharacter { field: "name" }),
            "{refused:?}"
        );
        assert!(rejects::<ConversationName>(json!(format!("a{refused}b"))));
    }
    assert!(accepts::<ConversationName>(json!("x".repeat(64))));
    assert!(rejects::<ConversationName>(json!("x".repeat(65))));
    assert!(rejects::<ConversationName>(json!("")));
}

#[test]
fn member_query_bounds() {
    assert!(MemberQuery::new("é".repeat(MAX_MEMBER_QUERY_CHARS)).is_ok());
    assert!(MemberQuery::new("é".repeat(MAX_MEMBER_QUERY_CHARS + 1)).is_err());
    assert!(MemberQuery::new("a").is_ok());
    assert!(MemberQuery::new("").is_err());
    assert_eq!(
        MemberQuery::new("   "),
        Err(ValidationError::Untrimmed { field: "query" })
    );
    assert!(MemberQuery::new("al ").is_ok());
    assert!(MemberQuery::new("a\nb").is_err());
    assert!(accepts::<MemberQuery>(json!("x".repeat(32))));
    assert!(rejects::<MemberQuery>(json!("x".repeat(33))));
    assert!(rejects::<MemberQuery>(json!(" ")));
}

#[test]
fn group_invitees_bounds() {
    assert!(GroupInvitees::new(users(1..=1)).is_err());
    assert!(GroupInvitees::new(users(1..=2)).is_ok());
    assert!(GroupInvitees::new(users(1..=9)).is_ok());
    assert_eq!(
        GroupInvitees::new(users(1..=10)),
        Err(ValidationError::OutOfRange {
            field: "user_ids",
            min: 2,
            max: 9,
            actual: 10
        })
    );
    assert_eq!(
        GroupInvitees::new(vec![user(1), user(2), user(1)]),
        Err(ValidationError::Duplicate { field: "user_ids" })
    );
    assert!(rejects::<GroupInvitees>(ids_json(1..=1)));
    assert!(accepts::<GroupInvitees>(ids_json(1..=2)));
    assert!(accepts::<GroupInvitees>(ids_json(1..=9)));
    assert!(rejects::<GroupInvitees>(ids_json(1..=10)));
    assert!(rejects::<GroupInvitees>(json!([3, 3])));
}

#[test]
fn blocked_ids_bounds() {
    assert!(BlockedIds::new(Vec::new()).is_ok());
    assert!(BlockedIds::new(users(1..=100)).is_ok());
    assert!(BlockedIds::new(users(1..=101)).is_err());
    assert_eq!(
        BlockedIds::new(vec![user(2), user(1)]),
        Err(ValidationError::Inconsistent { field: "blocked" })
    );
    assert!(BlockedIds::new(vec![user(2), user(2)]).is_err());
    assert!(accepts::<BlockedIds>(ids_json(1..=100)));
    assert!(rejects::<BlockedIds>(ids_json(1..=101)));
    assert!(rejects::<BlockedIds>(json!([5, 4])));
    assert_eq!(BlockedIds::default().as_slice(), &[]);
}

fn blocked_user(id: u64) -> BlockedUser {
    BlockedUser {
        user_id: user(id),
        nickname: Nickname::new(format!("m{id}")).unwrap(),
        avatar: None,
    }
}

#[test]
fn blocked_users_bounds() {
    let list = |ids: std::ops::RangeInclusive<u64>| ids.map(blocked_user).collect::<Vec<_>>();
    assert!(BlockedUsers::new(list(1..=100)).is_ok());
    assert!(BlockedUsers::new(list(1..=101)).is_err());
    assert_eq!(
        BlockedUsers::new(vec![blocked_user(1), blocked_user(1)]),
        Err(ValidationError::Duplicate { field: "users" })
    );
    assert!(accepts::<BlockedUsers>(json!(list(1..=100))));
    assert!(rejects::<BlockedUsers>(json!(list(1..=101))));
    let entry = json!({"user_id": 1, "nickname": "m1", "avatar": null});
    assert!(accepts::<BlockedUser>(entry.clone()));
    let mut without = entry;
    without.as_object_mut().unwrap().remove("avatar");
    assert!(rejects::<BlockedUser>(without));
}

fn member_match(id: u64) -> MemberMatch {
    MemberMatch {
        user_id: user(id),
        nickname: Nickname::new(format!("m{id}")).unwrap(),
        avatar: Some(AvatarId::new("a1").unwrap()),
        direct: DirectAvailability::Available,
    }
}

#[test]
fn member_matches_bounds() {
    let list = |ids: std::ops::RangeInclusive<u64>| ids.map(member_match).collect::<Vec<_>>();
    assert!(MemberMatches::new(list(1..=25)).is_ok());
    assert!(MemberMatches::new(list(1..=26)).is_err());
    assert!(MemberMatches::new(vec![member_match(3), member_match(3)]).is_err());
    assert!(accepts::<MemberMatches>(json!(list(1..=25))));
    assert!(rejects::<MemberMatches>(json!(list(1..=26))));
    let entry = json!({"user_id": 1, "nickname": "m1", "avatar": null, "direct": "banned"});
    assert!(accepts::<MemberMatch>(entry.clone()));
    for field in ["avatar", "direct"] {
        let mut without = entry.clone();
        without.as_object_mut().unwrap().remove(field);
        assert!(rejects::<MemberMatch>(without), "{field}");
    }
}

fn peer(id: u64, messages: u64) -> DirectPeer {
    DirectPeer {
        user_id: user(id),
        messages: PeerMessages::new(messages).unwrap(),
    }
}

#[test]
fn direct_peers_bounds() {
    assert!(PeerMessages::new(0).is_err());
    assert!(PeerMessages::new(1).is_ok());
    assert!(PeerMessages::new(u64::from(u32::MAX)).is_ok());
    assert!(PeerMessages::new(u64::from(u32::MAX) + 1).is_err());
    assert!(rejects::<DirectPeer>(json!({"user_id": 1, "messages": 0})));
    let list = |count: u64| (1..=count).map(|id| peer(id, 500 - id)).collect::<Vec<_>>();
    assert!(DirectPeers::new(list(200)).is_ok());
    assert!(DirectPeers::new(list(201)).is_err());
    assert!(DirectPeers::new(vec![peer(1, 5), peer(2, 5)]).is_ok());
    assert_eq!(
        DirectPeers::new(vec![peer(1, 4), peer(2, 5)]),
        Err(ValidationError::Inconsistent {
            field: "direct_peers"
        })
    );
    assert!(DirectPeers::new(vec![peer(1, 5), peer(1, 4)]).is_err());
    assert!(accepts::<DirectPeers>(json!(list(200))));
    assert!(rejects::<DirectPeers>(json!(list(201))));
    assert!(rejects::<DirectPeers>(
        json!([{"user_id": 1, "messages": 1}, {"user_id": 2, "messages": 2}])
    ));
}

#[test]
fn simple_enums_shapes() {
    let pairs: [(Value, Value); 10] = [
        (json!(ConversationKind::Direct), json!("direct")),
        (json!(ConversationKind::Group), json!("group")),
        (json!(ConversationState::Open), json!("open")),
        (json!(ConversationState::ReadOnly), json!("read_only")),
        (json!(ConversationState::Refused), json!("refused")),
        (json!(DirectPolicy::Everyone), json!("everyone")),
        (json!(DirectPolicy::Nobody), json!("nobody")),
        (json!(DirectAvailability::Available), json!("available")),
        (json!(DirectAvailability::Refused), json!("refused")),
        (json!(DirectAvailability::Banned), json!("banned")),
    ];
    for (value, expected) in pairs {
        assert_eq!(value, expected);
    }
    assert_eq!(DirectPolicy::default(), DirectPolicy::Everyone);
    assert!(rejects::<DirectPolicy>(json!("friends")));
    assert!(rejects::<ConversationKind>(json!("channel")));
}

#[test]
fn features_and_storage_shapes() {
    let features = ServerFeatures {
        playback: FeatureState::Enabled,
        music: FeatureState::Disabled,
        direct_messages: FeatureState::Enabled,
        groups: FeatureState::Disabled,
        server_photo: FeatureState::Enabled,
        link_previews: FeatureState::Disabled,
    };
    let expected = json!({"direct_messages": "enabled", "groups": "disabled",
        "server_photo": "enabled", "link_previews": "disabled",
        "playback": "enabled", "music": "disabled"});
    assert_eq!(serde_json::to_value(features).unwrap(), expected);
    assert_eq!(
        serde_json::from_value::<ServerFeatures>(expected.clone()).unwrap(),
        features
    );
    for field in ["direct_messages", "groups", "server_photo", "link_previews"] {
        let mut without = expected.clone();
        without.as_object_mut().unwrap().remove(field);
        assert!(rejects::<ServerFeatures>(without), "{field}");
    }
    assert_eq!(
        ServerFeatures::default().server_photo,
        FeatureState::Enabled
    );
    let storage = DirectStorage {
        conversations: 1,
        messages: 2,
        files: 3,
        bytes: u64::MAX,
    };
    let expected = json!({"conversations": 1, "messages": 2, "files": 3, "bytes": u64::MAX});
    assert_eq!(serde_json::to_value(storage).unwrap(), expected);
    assert_eq!(
        serde_json::from_value::<DirectStorage>(expected).unwrap(),
        storage
    );
}

#[test]
fn constants_of_version_nine() {
    assert_eq!(
        (MAX_CONVERSATION_PARTICIPANTS, MAX_GROUPS_PER_MEMBER),
        (10, 100)
    );
    assert_eq!(
        (
            CONVERSATION_PAGE_SIZE,
            MAX_UNREAD_CONVERSATIONS,
            MAX_DIRECT_PEERS
        ),
        (50, 100, 200)
    );
    assert_eq!(
        (MAX_BLOCKED, MEMBER_SEARCH_SIZE, MAX_MEMBER_QUERY_CHARS),
        (100, 25, 32)
    );
    assert_eq!((TYPING_TTL_SECS, TYPING_INTERVAL_SECS), (6, 3));
}
