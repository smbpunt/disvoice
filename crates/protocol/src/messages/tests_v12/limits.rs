//! Limits of the videos, in their request, their broadcast and the
//! snapshot.

use super::*;

/// F470, F472, F473: outside the ranges, the whole frame is refused, in the
/// request, in the broadcast and in the snapshot.
#[test]
fn limits_out_of_range_are_refused() {
    let everywhere = |limits: Value| {
        [
            read_client(json!({"request_id": 1, "type": "set_video_limits", "limits": limits}))
                .is_ok(),
            read_server(json!({"type": "video_limits_changed", "limits": limits})).is_ok(),
            read_server(refreshed(|server| server["video_limits"] = limits.clone())).is_ok(),
        ]
    };
    assert_eq!(everywhere(limits_json()), [true; 3]);
    for (field, value) in [
        ("share_definition", json!("p480")),
        ("share_frame_rate", json!(24)),
        ("share_bitrate", json!(500)),
        ("webcam_bitrate", json!(6001)),
        ("webcams_per_channel", json!(0)),
        ("webcams_per_channel", json!(17)),
    ] {
        let mut limits = limits_json();
        limits[field] = value.clone();
        assert_eq!(everywhere(limits), [false; 3], "{field}: {value}");
        let mut limits = limits_json();
        limits.as_object_mut().unwrap().remove(field);
        // In the request, unchanged (F624).
        assert_eq!(everywhere(limits), [true, false, false], "{field} absent");
    }
}

/// F622: a newer server can have a larger webcam or another frame rate: the
/// request stays refused, and what the server says is read as the closest
/// value that this version has.
#[test]
fn limits_of_a_newer_server_are_read_as_known_ones() {
    for (field, value, closest) in [
        ("share_frame_rate", json!(45), json!(30)),
        ("share_frame_rate", json!(120), json!(60)),
        ("share_definition", json!("p2160"), json!("p1440")),
        ("webcam_definition", json!("p1440"), json!("p1080")),
    ] {
        let mut limits = limits_json();
        limits[field] = value;
        let request = json!({"request_id": 1, "type": "set_video_limits", "limits": limits});
        assert!(read_client(request).is_err(), "{field}");
        let changed = json!({"type": "video_limits_changed", "limits": limits});
        let state = refreshed(|server| server["video_limits"] = limits.clone());
        for (frame, at) in [(changed, "/limits"), (state, "/server/video_limits")] {
            let read = serde_json::to_value(read_server(frame).unwrap()).unwrap();
            assert_eq!(read.pointer(at).unwrap()[field], closest, "{field}");
        }
    }
}

/// `view_refreshed` frame, its snapshot modified by `change`.
fn refreshed(change: impl FnOnce(&mut Value)) -> Value {
    let mut server = json!({"name": "s", "access": "public", "roles": crate::types::tests_v17::roles_json(),
        "categories": [], "channels": [], "users": [], "voice_states": [], "unread": [],
        "shares": [], "playbacks": [], "webcams": [{"user_id": 4, "channel_id": 2}],
        "video_limits": limits_json(), "priority_attenuation_percent": 70,
        "file_limits": {"max_file_bytes": 10_485_760}, "gif_library": "enabled",
        "storage_alert": {"kind": "none"}, "member_count": 1,
        "profile_features": {"taglines": "enabled", "links": "enabled", "photos": "enabled"},
        "photo": null, "theme": null,
        "features": {"direct_messages": "enabled", "groups": "enabled",
                     "server_photo": "enabled", "link_previews": "enabled",
                     "playback": "enabled", "music": "disabled"},
        "direct_peers": []});
    change(&mut server);
    json!({"type": "view_refreshed", "server": server})
}

#[test]
fn the_snapshot_carries_the_webcams_and_the_limits() {
    let read = read_server(refreshed(|_| {})).unwrap();
    let ServerMessage::ViewRefreshed { server } = &read else {
        panic!("not a snapshot: {read:?}");
    };
    assert_eq!(server.video_limits, limits());
    let webcam = WebcamInfo {
        user_id: user(4),
        channel_id: channel(2),
    };
    assert_eq!(server.webcams, [webcam]);
    assert_eq!(serde_json::to_value(&read).unwrap(), refreshed(|_| {}));
    for field in ["webcams", "video_limits"] {
        let absent = refreshed(|server| {
            server.as_object_mut().unwrap().remove(field);
        });
        assert!(read_server(absent).is_err(), "{field}");
    }
}
