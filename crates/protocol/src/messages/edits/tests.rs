//! A field left out is not a field at `null`, and changes nothing (F624).

use serde_json::{Value, json};

use super::*;
use crate::{
    ClientFrame, ClientMessage, FileRequest, LinkPreviewRequest, PreviewDomain, VideoDefinition,
    VideoRequest,
};

/// Reads a request with these fields, and checks that it is written the same.
fn read(message_type: &str, fields: Value) -> Result<ClientMessage, serde_json::Error> {
    let mut frame = json!({"request_id": 1, "type": message_type});
    let fields = fields.as_object().unwrap().clone();
    frame.as_object_mut().unwrap().extend(fields);
    let read: ClientFrame = serde_json::from_value(frame.clone())?;
    assert_eq!(serde_json::to_value(&read).unwrap(), frame);
    Ok(read.message)
}

fn storage(fields: Value) -> Result<StorageLimitsEdit, serde_json::Error> {
    match read("set_storage_limits", fields)? {
        ClientMessage::Files(FileRequest::SetStorageLimits(edit)) => Ok(edit),
        other => panic!("{other:?}"),
    }
}

fn videos(limits: Value) -> Result<VideoLimitsEdit, serde_json::Error> {
    match read("set_video_limits", json!({ "limits": limits }))? {
        ClientMessage::Video(VideoRequest::SetVideoLimits { limits }) => Ok(limits),
        other => panic!("{other:?}"),
    }
}

fn previews(fields: Value) -> Result<LinkPreviewSettingsEdit, serde_json::Error> {
    match read("set_link_preview_settings", fields)? {
        ClientMessage::LinkPreview(LinkPreviewRequest::SetLinkPreviewSettings(edit)) => Ok(edit),
        other => panic!("{other:?}"),
    }
}

fn current_storage() -> StorageLimits {
    StorageLimits {
        max_file_bytes: MaxFileSize::new(20 << 20).unwrap(),
        total_quota_bytes: Some(QuotaBytes::new(900).unwrap()),
        member_quota_bytes: Some(QuotaBytes::new(90).unwrap()),
        alert_percent: AlertPercent::new(70).unwrap(),
    }
}

fn current_previews() -> LinkPreviewSettings {
    let domains = |name| PreviewDomains::new(vec![PreviewDomain::new(name).unwrap()]).unwrap();
    LinkPreviewSettings {
        state: FeatureState::Enabled,
        allowed_domains: domains("good.example"),
        blocked_domains: domains("bad.example"),
    }
}

/// `current` once each of these fields alone is applied to it, as JSON: only
/// that field moved.
fn each_alone<T: Serialize>(current: &T, fields: Value, apply: impl Fn(Value) -> T) {
    let current = serde_json::to_value(current).unwrap();
    let fields = fields.as_object().unwrap();
    assert_eq!(fields.len(), current.as_object().unwrap().len());
    for (field, value) in fields {
        let mut expected = current.clone();
        assert_ne!(&expected[field], value, "{field}");
        expected[field] = value.clone();
        let after = apply(json!({ field: value }));
        assert_eq!(serde_json::to_value(after).unwrap(), expected, "{field}");
    }
}

#[test]
fn each_setting_alone_leaves_the_others() {
    each_alone(
        &current_storage(),
        json!({"max_file_bytes": 10_485_760, "total_quota_bytes": 5, "member_quota_bytes": 6,
               "alert_percent": 50}),
        |fields| storage(fields).unwrap().applied_to(current_storage()),
    );
    each_alone(
        &VideoLimits::default(),
        json!({"share_definition": "p720", "share_frame_rate": 30, "share_bitrate": 6000,
               "webcam_definition": "p480", "webcam_bitrate": 900, "webcams_per_channel": 4}),
        |fields| videos(fields).unwrap().applied_to(VideoLimits::default()),
    );
    each_alone(
        &current_previews(),
        json!({"state": "disabled", "allowed_domains": [], "blocked_domains": ["a.example"]}),
        |fields| previews(fields).unwrap().applied_to(current_previews()),
    );
}

#[test]
fn absent_and_null_are_not_the_same() {
    let removed = storage(json!({"total_quota_bytes": null})).unwrap();
    assert_eq!(removed.total_quota_bytes, Edit::To(None));
    assert_eq!(removed.member_quota_bytes, Edit::Unchanged);
    let after = removed.applied_to(current_storage());
    assert_eq!(after.total_quota_bytes, None);
    assert_eq!(
        after.member_quota_bytes,
        current_storage().member_quota_bytes
    );
    // Where `null` is no value, it is not read as « left out ».
    for field in ["max_file_bytes", "alert_percent"] {
        assert!(storage(json!({ field: null })).is_err(), "{field}");
    }
    assert!(videos(json!({"webcam_bitrate": null})).is_err());
    assert!(previews(json!({"state": null})).is_err());
    assert!(previews(json!({"allowed_domains": null})).is_err());
}

#[test]
fn a_request_without_any_setting_changes_nothing() {
    let edit = storage(json!({})).unwrap();
    assert_eq!(edit.applied_to(current_storage()), current_storage());
    let limits = VideoLimits {
        share_definition: ShareDefinition::new(VideoDefinition::P720).unwrap(),
        ..VideoLimits::default()
    };
    assert_eq!(videos(json!({})).unwrap().applied_to(limits), limits);
    let edit = previews(json!({})).unwrap();
    assert_eq!(edit.applied_to(current_previews()), current_previews());
}

#[test]
fn a_whole_group_replaces_everything() {
    let limits = current_storage();
    let other = StorageLimits {
        total_quota_bytes: None,
        alert_percent: AlertPercent::new(1).unwrap(),
        ..limits
    };
    assert_eq!(StorageLimitsEdit::from(other).applied_to(limits), other);
}

/// Left out, neither opens the server nor takes a channel out of its category.
#[test]
fn a_lone_setting_cannot_be_left_out() {
    assert!(read("set_server_password", json!({})).is_err());
    assert!(read("set_server_password", json!({"password": null})).is_ok());
    let place = json!({"channel_id": 1, "position": 0, "confirmed": null});
    assert!(read("move_channel", place.clone()).is_err());
    let mut outside = place;
    outside["category_id"] = Value::Null;
    assert!(read("move_channel", outside).is_ok());
}
