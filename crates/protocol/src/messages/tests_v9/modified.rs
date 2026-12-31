//! Messages and types of the previous versions that version 9 changes:
//! `welcome`, `ServerSnapshot`, `Profile`, `UploadTarget`,
//! `CleanupTarget` and `storage`.

use serde_json::{Value, json};

use super::{assert_server, read_client, user};
use crate::*;

fn welcome_json() -> Value {
    let snapshot = json!({"name": "s", "access": "public", "default_bitrate": 64, "roles": crate::types::tests_v17::roles_json(),
        "categories": [], "channels": [], "users": [], "voice_states": [],
        "unread": [{"channel_id": 41, "count": 2, "mentions": 0, "everyone_mentions": 0,
                    "replies": 0}],
        "shares": [], "webcams": [], "playbacks": [], "video_limits": VideoLimits::default(),
        "priority_attenuation_percent": 70,
        "file_limits": {"max_file_bytes": 10_485_760}, "gif_library": "enabled",
        "storage_alert": {"kind": "none"}, "member_count": 3,
        "profile_features": {"photos": "enabled", "links": "enabled", "taglines": "enabled"},
        "photo": "p1", "theme": null,
        "features": {"direct_messages": "enabled", "groups": "disabled",
                     "server_photo": "enabled", "link_previews": "disabled",
                     "playback": "enabled", "music": "disabled"},
        "direct_peers": [{"user_id": 3, "messages": 12}, {"user_id": 2, "messages": 1}]});
    json!({"type": "welcome", "user_id": 1, "nickname": "alice", "server": snapshot, "file_token": "A".repeat(43), "direct_policy": "nobody",
        "blocked": [2, 5]})
}

#[test]
fn welcome_carries_the_direct_fields() {
    let frame = welcome_json();
    let read: ServerMessage = serde_json::from_value(frame.clone()).unwrap();
    let ServerMessage::Welcome(welcome) = &read else {
        panic!("not a welcome: {read:?}");
    };
    assert_eq!(welcome.direct_policy, DirectPolicy::Nobody);
    assert_eq!(welcome.blocked.as_slice(), &[user(2), user(5)]);
    assert_eq!(welcome.server.photo, Some(AvatarId::new("p1").unwrap()));
    assert_eq!(welcome.server.features.groups, FeatureState::Disabled);
    assert_eq!(welcome.server.direct_peers.as_slice()[0].messages.get(), 12);
    assert_eq!(serde_json::to_value(&read).unwrap(), frame);
    for field in ["direct_policy", "blocked"] {
        let mut without = frame.clone();
        without.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ServerMessage>(without).is_err());
    }
    for field in ["photo", "features", "direct_peers"] {
        let mut without = frame.clone();
        without["server"].as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ServerMessage>(without).is_err());
    }
    let mut no_photo = frame.clone();
    no_photo["server"]["photo"] = Value::Null;
    assert!(serde_json::from_value::<ServerMessage>(no_photo).is_ok());
}

#[test]
fn welcome_lists_are_bounded() {
    let read = |field: &str, value: Value| {
        let mut frame = welcome_json();
        if field == "blocked" {
            frame["blocked"] = value;
        } else {
            frame["server"][field] = value;
        }
        serde_json::from_value::<ServerMessage>(frame)
    };
    assert!(read("blocked", json!((1..=100).collect::<Vec<_>>())).is_ok());
    assert!(read("blocked", json!((1..=101).collect::<Vec<_>>())).is_err());
    assert!(read("blocked", json!([5, 2])).is_err());
    let peers = |count: u64| {
        json!(
            (1..=count)
                .map(|id| json!({"user_id": id, "messages": 1}))
                .collect::<Vec<_>>()
        )
    };
    assert!(read("direct_peers", peers(200)).is_ok());
    assert!(read("direct_peers", peers(201)).is_err());
}

#[test]
fn profile_carries_direct() {
    let full = json!({"user_id": 7, "nickname": "Alice", "roles": [4], "protections": [], "status": null,
        "tagline": null, "links": [], "avatar": null, "member_since": 0, "message_count": 0,
        "direct": "banned"});
    let profile: Profile = serde_json::from_value(full.clone()).unwrap();
    assert_eq!(profile.direct, DirectAvailability::Banned);
    let mut without = full;
    without.as_object_mut().unwrap().remove("direct");
    assert!(serde_json::from_value::<Profile>(without).is_err());
}

fn begin(target: Value, kind: Value, thumbnail: Value) -> Result<ClientFrame, serde_json::Error> {
    read_client(
        json!({"request_id": 1, "type": "begin_upload", "target": target,
        "file": {"name": "s.png", "size": 1000, "kind": kind, "thumbnail_size": thumbnail}}),
    )
}

fn square(side: u64) -> Value {
    json!({"type": "image", "format": "webp", "width": side, "height": side})
}

/// The picture of the server follows the rules of the profile picture.
#[test]
fn server_photo_upload_is_a_square_picture() {
    let target = json!({"kind": "server_photo"});
    let read = begin(target.clone(), square(256), Value::Null).unwrap();
    let ClientMessage::Files(FileRequest::BeginUpload(request)) = read.message else {
        panic!("not a begin_upload");
    };
    assert_eq!(request.target(), UploadTarget::ServerPhoto);
    assert!(matches!(
        request.file().content,
        UploadContent::Avatar { .. }
    ));
    assert_eq!(
        serde_json::to_value(request.target()).unwrap(),
        json!({"kind": "server_photo"})
    );
    assert!(begin(target.clone(), square(257), Value::Null).is_err());
    assert!(begin(target.clone(), square(64), json!(100)).is_err());
    assert!(begin(target, json!({"type": "file"}), Value::Null).is_err());
    let channel = json!({"kind": "channel", "channel_id": 2});
    assert!(begin(channel, square(64), Value::Null).is_err());
}

#[test]
fn direct_messages_cleanup_target() {
    let target = json!({"kind": "direct_messages_older_than", "days": 30});
    for frame in [
        json!({"request_id": 1, "type": "plan_cleanup", "target": target.clone()}),
        json!({"request_id": 1, "type": "apply_cleanup", "target": target.clone(),
               "deletions": "allow"}),
    ] {
        let read = read_client(frame.clone()).unwrap();
        assert_eq!(serde_json::to_value(&read).unwrap(), frame);
    }
    let action = CleanupAction::DirectMessagesOlderThan {
        days: Days::new(30).unwrap(),
    };
    assert_eq!(
        CleanupTarget::from(action),
        CleanupTarget::DirectMessagesOlderThan {
            days: Days::new(30).unwrap()
        }
    );
    for days in [0, MAX_CLEANUP_DAYS + 1] {
        let frame = json!({"request_id": 1, "type": "plan_cleanup",
            "target": {"kind": "direct_messages_older_than", "days": days}});
        assert!(read_client(frame).is_err(), "{days}");
    }
    assert_server(
        ServerMessage::CleanupApplied(CleanupReport {
            request_id: RequestId(4),
            target: CleanupTarget::from(action),
            count: CleanupCount {
                messages: 1,
                files: 2,
                bytes: 3,
            },
        }),
        json!({"type": "cleanup_applied", "request_id": 4, "target": target,
               "count": {"messages": 1, "files": 2, "bytes": 3}}),
    );
}

#[test]
fn storage_carries_the_direct_messages_and_the_server_photo() {
    let frame = json!({"type": "storage", "request_id": 3, "database_bytes": 1,
        "files_bytes": 2, "gif_library_bytes": 3, "avatars_bytes": 4,
        "server_photo_bytes": 5, "server_theme_bytes": 6, "link_previews_bytes": 12,
        "direct_messages": {"conversations": 6, "messages": 7, "files": 8, "bytes": 9},
        "disk_free_bytes": 10, "disk_total_bytes": 11, "max_file_bytes": 10_485_760,
        "total_quota_bytes": null, "member_quota_bytes": null, "alert_percent": 80,
        "total_quota_source": "settings", "channels": [], "largest": []});
    let read: ServerMessage = serde_json::from_value(frame.clone()).unwrap();
    let ServerMessage::Storage(report) = &read else {
        panic!("not a storage: {read:?}");
    };
    assert_eq!(report.server_photo_bytes, 5);
    assert_eq!(report.direct_messages.conversations, 6);
    assert_eq!(serde_json::to_value(&read).unwrap(), frame);
    for field in ["server_photo_bytes", "direct_messages"] {
        let mut without = frame.clone();
        without.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ServerMessage>(without).is_err());
    }
}
