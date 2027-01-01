//! Frames added or modified by version 8 (V1.7): round trip of each new
//! message against a hand-written frame, and frames that must be refused.

use serde_json::{Value, json};

use crate::*;

mod largest;
mod reads;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn nickname(text: &str) -> Nickname {
    Nickname::new(text).unwrap()
}

fn github(handle: &str) -> ProfileLink {
    ProfileLink {
        site: LinkSite::Github,
        handle: LinkHandle::new(handle).unwrap(),
    }
}

/// The message gives this hand-written frame, and the frame reads back as
/// the message.
fn assert_client(message: ProfileRequest, expected: Value) {
    let message = ClientMessage::Profile(message);
    let frame = ClientFrame {
        request_id: RequestId(1),
        message: message.clone(),
    };
    assert_eq!(serde_json::to_value(&frame).unwrap(), expected);
    let read: ClientFrame = serde_json::from_value(expected).unwrap();
    assert_eq!(read.message, message);
}

/// Same for a message of the server.
fn assert_server(message: ServerMessage, expected: Value) {
    assert_eq!(serde_json::to_value(&message).unwrap(), expected);
    let read: ServerMessage = serde_json::from_value(expected).unwrap();
    assert_eq!(read, message);
}

fn profile() -> Profile {
    Profile {
        user_id: user(7),
        nickname: nickname("Alice"),
        standing: crate::types::tests_v17::admin(),
        status: Some(Status::DoNotDisturb),
        tagline: Some(Tagline::new("Toujours en vocal").unwrap()),
        links: ProfileLinks::new(vec![
            github("alice"),
            ProfileLink {
                site: LinkSite::Youtube,
                handle: LinkHandle::new("alice.tv").unwrap(),
            },
        ])
        .unwrap(),
        avatar: Some(AvatarId::new("a_1-x").unwrap()),
        member_since: Timestamp(1_000),
        message_count: MemberCount::new(42).unwrap(),
        direct: DirectAvailability::Refused,
    }
}

#[test]
fn profile_constants() {
    assert_eq!(
        (MAX_TAGLINE_CHARS, MAX_PROFILE_LINKS, MAX_LINK_HANDLE_CHARS),
        (100, 5, 64)
    );
    assert_eq!(
        (MAX_AVATAR_BYTES, MAX_AVATAR_PIXELS, MAX_AVATAR_ID_CHARS),
        (262_144, 256, 128)
    );
    assert_eq!(MAX_MENTION_SPANS, 100);
}

#[test]
fn nickname_and_status_requests() {
    assert_client(
        ProfileRequest::SetNickname {
            user_id: user(7),
            nickname: nickname("Bob"),
        },
        json!({"request_id": 1, "type": "set_nickname", "user_id": 7, "nickname": "Bob"}),
    );
    for (status, text) in [
        (Status::Online, "online"),
        (Status::Away, "away"),
        (Status::DoNotDisturb, "do_not_disturb"),
        (Status::Invisible, "invisible"),
    ] {
        assert_client(
            ProfileRequest::SetStatus { status },
            json!({"request_id": 1, "type": "set_status", "status": text}),
        );
    }
}

#[test]
fn tagline_and_link_requests() {
    assert_client(
        ProfileRequest::SetTagline {
            tagline: Some(Tagline::new("Salut").unwrap()),
        },
        json!({"request_id": 1, "type": "set_tagline", "tagline": "Salut"}),
    );
    assert_client(
        ProfileRequest::SetTagline { tagline: None },
        json!({"request_id": 1, "type": "set_tagline", "tagline": null}),
    );
    assert_client(
        ProfileRequest::SetLinks {
            links: ProfileLinks::new(vec![github("alice")]).unwrap(),
        },
        json!({"request_id": 1, "type": "set_links",
               "links": [{"site": "github", "handle": "alice"}]}),
    );
    assert_client(
        ProfileRequest::SetLinks {
            links: ProfileLinks::default(),
        },
        json!({"request_id": 1, "type": "set_links", "links": []}),
    );
    assert_client(
        ProfileRequest::ClearTagline { user_id: user(7) },
        json!({"request_id": 1, "type": "clear_tagline", "user_id": 7}),
    );
    assert_client(
        ProfileRequest::RemoveLink {
            user_id: user(7),
            link: github("alice"),
        },
        json!({"request_id": 1, "type": "remove_link", "user_id": 7,
               "link": {"site": "github", "handle": "alice"}}),
    );
}

#[test]
fn avatar_and_profile_requests() {
    assert_client(
        ProfileRequest::SetAvatar {
            upload_id: UploadId::new(3).unwrap(),
        },
        json!({"request_id": 1, "type": "set_avatar", "upload_id": 3}),
    );
    assert_client(
        ProfileRequest::RemoveAvatar { user_id: user(7) },
        json!({"request_id": 1, "type": "remove_avatar", "user_id": 7}),
    );
    assert_client(
        ProfileRequest::FetchProfile { user_id: user(7) },
        json!({"request_id": 1, "type": "fetch_profile", "user_id": 7}),
    );
}

#[test]
fn auth_carries_the_status() {
    let auth = ClientMessage::Auth(AuthRequest {
        protocol_version: PROTOCOL_VERSION,
        public_key: PublicKey::from_bytes([1; 32]),
        nickname: nickname("alice"),
        password: None,
        signature: Signature::from_bytes([2; 64]),
        status: Status::Invisible,
    });
    let expected = json!({"request_id": 1, "type": "auth", "protocol_version": PROTOCOL_VERSION,
        "public_key": "01".repeat(32), "nickname": "alice", "password": null,
        "signature": "02".repeat(64), "status": "invisible"});
    let frame = ClientFrame {
        request_id: RequestId(1),
        message: auth.clone(),
    };
    assert_eq!(serde_json::to_value(&frame).unwrap(), expected);
    let mut without = expected.clone();
    without.as_object_mut().unwrap().remove("status");
    assert!(serde_json::from_value::<ClientFrame>(without).is_err());
    let read: ClientFrame = serde_json::from_value(expected).unwrap();
    assert_eq!(read.message, auth);
}

#[test]
fn profile_events_shapes() {
    let event = |event: ProfileEvent| ServerMessage::Profile(event);
    assert_server(
        event(ProfileEvent::NicknameChanged {
            user_id: user(7),
            nickname: nickname("Bob"),
        }),
        json!({"type": "nickname_changed", "user_id": 7, "nickname": "Bob"}),
    );
    assert_server(
        event(ProfileEvent::StatusChanged {
            user_id: user(7),
            status: Status::Away,
        }),
        json!({"type": "status_changed", "user_id": 7, "status": "away"}),
    );
    assert_server(
        event(ProfileEvent::ProfileChanged { user_id: user(7) }),
        json!({"type": "profile_changed", "user_id": 7}),
    );
    for (action, text) in [
        (ProfileModeration::NicknameChanged, "nickname_changed"),
        (ProfileModeration::TaglineCleared, "tagline_cleared"),
        (ProfileModeration::LinkRemoved, "link_removed"),
        (ProfileModeration::AvatarRemoved, "avatar_removed"),
    ] {
        assert_server(
            event(ProfileEvent::ProfileModerated { action }),
            json!({"type": "profile_moderated", "action": text}),
        );
    }
    assert_server(
        event(ProfileEvent::AvatarChanged {
            user_id: user(7),
            avatar: Some(AvatarId::new("p2").unwrap()),
        }),
        json!({"type": "avatar_changed", "user_id": 7, "avatar": "p2"}),
    );
    assert_server(
        event(ProfileEvent::AvatarChanged {
            user_id: user(7),
            avatar: None,
        }),
        json!({"type": "avatar_changed", "user_id": 7, "avatar": null}),
    );
}

#[test]
fn profile_answer_and_server_counters_shapes() {
    assert_server(
        ServerMessage::Profile(ProfileEvent::Profile {
            request_id: RequestId(4),
            profile: profile(),
        }),
        json!({"type": "profile", "request_id": 4, "profile": {
            "user_id": 7, "nickname": "Alice", "roles": [1], "protections": ["admin"], "status": "do_not_disturb",
            "tagline": "Toujours en vocal",
            "links": [{"site": "github", "handle": "alice"},
                      {"site": "youtube", "handle": "alice.tv"}],
            "avatar": "a_1-x", "member_since": 1000, "message_count": 42,
            "direct": "refused"}}),
    );
    let features = ProfileFeatures {
        photos: FeatureState::Disabled,
        links: FeatureState::Enabled,
        taglines: FeatureState::Disabled,
    };
    assert_server(
        ServerMessage::Profile(ProfileEvent::ProfileFeaturesChanged { features }),
        json!({"type": "profile_features_changed",
               "features": {"photos": "disabled", "links": "enabled", "taglines": "disabled"}}),
    );
    assert_server(
        ServerMessage::Profile(ProfileEvent::MemberCountChanged {
            count: MemberCount::new(41).unwrap(),
        }),
        json!({"type": "member_count_changed", "count": 41}),
    );
}

#[test]
fn new_error_codes_shapes() {
    let error = |error: ErrorCode| ServerMessage::Error {
        request_id: Some(RequestId(2)),
        error,
    };
    assert_server(
        error(ErrorCode::ProfilePartDisabled),
        json!({"type": "error", "request_id": 2, "error": {"code": "profile_part_disabled"}}),
    );
    assert_server(
        error(ErrorCode::AvatarTooLarge {
            max_bytes: AvatarSize::new(MAX_AVATAR_BYTES).unwrap(),
        }),
        json!({"type": "error", "request_id": 2,
               "error": {"code": "avatar_too_large", "max_bytes": 262_144}}),
    );
    assert_server(
        error(ErrorCode::NotAnImage),
        json!({"type": "error", "request_id": 2, "error": {"code": "not_an_image"}}),
    );
}

#[test]
fn welcome_carries_nickname_and_server_counters() {
    let snapshot = json!({"name": "s", "access": "public", "roles": crate::types::tests_v17::roles_json(),
        "categories": [], "channels": [],
        "users": [{"user_id": 1, "nickname": "alice", "roles": [4], "protections": [],
                   "status": "invisible", "avatar": null},
                  {"user_id": 2, "nickname": "bob", "roles": [1], "protections": ["admin"],
                   "status": "do_not_disturb", "avatar": "b2"}],
        "voice_states": [], "unread": [], "shares": [], "webcams": [], "playbacks": [],
        "video_limits": VideoLimits::default(),
        "priority_attenuation_percent": 70,
        "file_limits": {"max_file_bytes": 10_485_760}, "gif_library": "enabled",
        "storage_alert": {"kind": "none"}, "member_count": 41,
        "profile_features": {"photos": "enabled", "links": "disabled", "taglines": "enabled"},
        "photo": null, "theme": null, "direct_peers": [],
        "features": {"direct_messages": "enabled", "groups": "enabled", "server_photo": "enabled",
                     "link_previews": "enabled", "playback": "enabled", "music": "disabled"}});
    let welcome = json!({"type": "welcome", "user_id": 1, "nickname": "alice",
        "server": snapshot, "file_token": "A".repeat(43),
        "direct_policy": "everyone", "blocked": []});
    let read: ServerMessage = serde_json::from_value(welcome.clone()).unwrap();
    let ServerMessage::Welcome(parsed) = &read else {
        panic!("not a welcome: {read:?}");
    };
    assert_eq!(parsed.nickname.as_str(), "alice");
    assert_eq!(
        parsed.server.member_count.map(|count| count.get()),
        Some(41)
    );
    assert_eq!(parsed.server.profile_features.links, FeatureState::Disabled);
    assert_eq!(parsed.server.users[0].status, Status::Invisible);
    assert_eq!(
        parsed.server.users[1].avatar.as_ref().map(AvatarId::as_str),
        Some("b2")
    );
    assert_eq!(serde_json::to_value(&read).unwrap(), welcome);
    // Whoever does not see the members is not told how many there are (F602).
    let mut uncounted = welcome.clone();
    uncounted["server"]["member_count"] = json!(null);
    let read: ServerMessage = serde_json::from_value(uncounted.clone()).unwrap();
    assert_eq!(serde_json::to_value(&read).unwrap(), uncounted);
    let mut without = welcome.clone();
    without.as_object_mut().unwrap().remove("nickname");
    assert!(serde_json::from_value::<ServerMessage>(without).is_err());
    for field in ["member_count", "profile_features"] {
        let mut without = welcome.clone();
        without["server"].as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ServerMessage>(without).is_err());
    }
    for field in ["status", "avatar"] {
        let mut without = welcome.clone();
        without["server"]["users"][0]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(serde_json::from_value::<ServerMessage>(without).is_err());
    }
}

/// `user_connected` carries the status and the picture of the user, both
/// required (`null`: no picture).
#[test]
fn user_connected_carries_status_and_avatar() {
    let connected = |status: Status, avatar: Option<&str>| ServerMessage::UserConnected {
        user: OnlineUser {
            user_id: user(3),
            nickname: nickname("carol"),
            standing: crate::types::tests_v17::member(),
            status,
            avatar: avatar.map(|id| AvatarId::new(id).unwrap()),
        },
    };
    assert_server(
        connected(Status::Away, Some("c3")),
        json!({"type": "user_connected", "user": {"user_id": 3, "nickname": "carol",
               "roles": [4], "protections": [], "status": "away", "avatar": "c3"}}),
    );
    let frame = json!({"type": "user_connected", "user": {"user_id": 3,
        "nickname": "carol", "roles": [4], "protections": [], "status": "online", "avatar": null}});
    assert_server(connected(Status::Online, None), frame.clone());
    for field in ["status", "avatar"] {
        let mut without = frame.clone();
        without["user"].as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ServerMessage>(without).is_err());
    }
}
