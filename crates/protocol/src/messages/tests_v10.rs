//! Frames added or modified by version 10 (V1.9, link previews): round trip
//! of each new message against a hand-written frame, frames that must be
//! refused, and no message about a loading (F424).

use serde_json::{Value, json};

use crate::*;

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn message_id(id: u64) -> MessageId {
    MessageId::new(id).unwrap()
}

/// The request gives this hand-written frame, and the frame reads back as
/// the request.
fn assert_client(message: LinkPreviewRequest, expected: Value) {
    let message = ClientMessage::LinkPreview(message);
    let frame = ClientFrame {
        request_id: RequestId(1),
        message: message.clone(),
    };
    assert_eq!(serde_json::to_value(&frame).unwrap(), expected);
    let read: ClientFrame = serde_json::from_value(expected).unwrap();
    assert_eq!(read.message, message);
}

/// Same for a message of the server.
fn assert_server(message: LinkPreviewEvent, expected: Value) {
    let message = ServerMessage::LinkPreview(message);
    assert_eq!(serde_json::to_value(&message).unwrap(), expected);
    let read: ServerMessage = serde_json::from_value(expected).unwrap();
    assert_eq!(read, message);
}

fn preview_json() -> Value {
    json!({"url": "https://exemple.fr/a", "address": "https://exemple.fr/a",
           "host": "exemple.fr",
           "content": {"kind": "video", "title": "Clip", "author": null,
                       "thumbnail": {"id": "t1", "width": 320, "height": 180}}})
}

fn preview() -> LinkPreview {
    serde_json::from_value(preview_json()).unwrap()
}

fn settings_json() -> Value {
    json!({"state": "enabled", "allowed_domains": [], "blocked_domains": ["evil.example"]})
}

fn settings() -> LinkPreviewSettings {
    LinkPreviewSettings {
        state: FeatureState::Enabled,
        allowed_domains: PreviewDomains::default(),
        blocked_domains: PreviewDomains::new(vec![PreviewDomain::new("evil.example").unwrap()])
            .unwrap(),
    }
}

fn with_type(kind: &str, mut fields: Value) -> Value {
    fields["type"] = json!(kind);
    fields
}

#[test]
fn requests() {
    assert_client(
        LinkPreviewRequest::RemoveLinkPreview {
            message_id: message_id(9),
        },
        json!({"request_id": 1, "type": "remove_link_preview", "message_id": 9}),
    );
    assert_client(
        LinkPreviewRequest::GetLinkPreviewSettings,
        json!({"request_id": 1, "type": "get_link_preview_settings"}),
    );
    let mut frame = with_type("set_link_preview_settings", settings_json());
    frame["request_id"] = json!(1);
    assert_client(
        LinkPreviewRequest::SetLinkPreviewSettings(settings().into()),
        frame,
    );
}

#[test]
fn settings_out_of_the_rules_are_refused() {
    let set = |fields: Value| {
        let mut frame = with_type("set_link_preview_settings", fields);
        frame["request_id"] = json!(1);
        serde_json::from_value::<ClientFrame>(frame)
    };
    assert!(set(settings_json()).is_ok());
    let domains: Vec<String> = (0..=MAX_PREVIEW_DOMAINS)
        .map(|n| format!("d{n}.fr"))
        .collect();
    for field in ["allowed_domains", "blocked_domains"] {
        let mut fields = settings_json();
        fields[field] = json!(domains);
        assert!(set(fields).is_err(), "{field}: 101 domains");
        let mut fields = settings_json();
        fields[field] = json!(["https://a.fr"]);
        assert!(set(fields).is_err(), "{field}: scheme");
        let mut fields = settings_json();
        fields.as_object_mut().unwrap().remove(field);
        assert!(set(fields).is_ok(), "{field}: absent, unchanged (F624)");
    }
    let mut fields = settings_json();
    fields["state"] = json!("on");
    assert!(set(fields).is_err());
}

#[test]
fn events() {
    assert_server(
        LinkPreviewEvent::LinkPreviewAdded {
            channel_id: channel(4),
            message_id: message_id(9),
            preview: preview(),
        },
        json!({"type": "link_preview_added", "channel_id": 4, "message_id": 9,
               "preview": preview_json()}),
    );
    assert_server(
        LinkPreviewEvent::LinkPreviewRemoved {
            channel_id: channel(4),
            message_id: message_id(9),
        },
        json!({"type": "link_preview_removed", "channel_id": 4, "message_id": 9}),
    );
    assert_server(
        LinkPreviewEvent::LinkPreviewModerated {
            channel_id: channel(4),
            message_id: message_id(9),
        },
        json!({"type": "link_preview_moderated", "channel_id": 4, "message_id": 9}),
    );
    assert_server(
        LinkPreviewEvent::LinkPreviewSettings(settings()),
        with_type("link_preview_settings", settings_json()),
    );
}

#[test]
fn an_added_preview_out_of_the_rules_is_refused() {
    let added = |preview: Value| {
        let frame = json!({"type": "link_preview_added", "channel_id": 4, "message_id": 9,
                           "preview": preview});
        serde_json::from_value::<ServerMessage>(frame)
    };
    assert!(added(preview_json()).is_ok());
    let mut wrong = preview_json();
    wrong["content"]["title"] = json!("a\u{202e}b");
    assert!(added(wrong).is_err());
    let mut wrong = preview_json();
    wrong["host"] = json!("autre.fr");
    assert!(added(wrong).is_err());
    let mut wrong = preview_json();
    wrong["address"] = json!("https://exemple.fr/\u{200b}");
    assert!(added(wrong).is_err());
    let mut wrong = preview_json();
    wrong["content"]["thumbnail"]["width"] = json!(401);
    assert!(added(wrong).is_err());
    assert!(added(Value::Null).is_err());
}

#[test]
fn a_message_carries_its_preview() {
    let frame = |link_preview: Value| {
        json!({"type": "message_created", "message": {"id": 9, "channel_id": 4,
            "author_id": 1, "author_nickname": "alice", "author_avatar": null, "author_role": 4,
            "body": "voir https://exemple.fr/a", "attachments": [], "mention_spans": [], "kind": "text",
            "created_at": 0, "edited_at": null, "mentions": {"kind": "users", "users": []},
            "reply": null, "pin": "unpinned", "link_preview": link_preview}})
    };
    for link_preview in [Value::Null, preview_json()] {
        let read: ServerMessage = serde_json::from_value(frame(link_preview.clone())).unwrap();
        let ServerMessage::MessageCreated { message } = &read else {
            panic!("not a message: {read:?}");
        };
        assert_eq!(message.link_preview.is_some(), !link_preview.is_null());
        assert_eq!(serde_json::to_value(&read).unwrap(), frame(link_preview));
    }
    let mut absent = frame(Value::Null);
    absent["message"]
        .as_object_mut()
        .unwrap()
        .remove("link_preview");
    assert!(serde_json::from_value::<ServerMessage>(absent).is_err());
    let mut wrong = preview_json();
    wrong["content"]["title"] = json!("");
    assert!(serde_json::from_value::<ServerMessage>(frame(wrong)).is_err());
}

/// Name of each message of the server about link previews. Exhaustive and
/// without wildcard: a new message forces a look at F424.
fn event_name(event: &LinkPreviewEvent) -> &'static str {
    match event {
        LinkPreviewEvent::LinkPreviewAdded { .. } => "link_preview_added",
        LinkPreviewEvent::LinkPreviewRemoved { .. } => "link_preview_removed",
        LinkPreviewEvent::LinkPreviewModerated { .. } => "link_preview_moderated",
        LinkPreviewEvent::LinkPreviewSettings(_) => "link_preview_settings",
    }
}

/// F424: no message says that a loading is under way or failed, nor why.
/// The four messages of version 10 are a whole preview, its removal, its
/// removal by an admin and the settings; no error code is about a preview.
#[test]
fn no_message_tells_about_a_loading() {
    let events = [
        LinkPreviewEvent::LinkPreviewAdded {
            channel_id: channel(4),
            message_id: message_id(9),
            preview: preview(),
        },
        LinkPreviewEvent::LinkPreviewRemoved {
            channel_id: channel(4),
            message_id: message_id(9),
        },
        LinkPreviewEvent::LinkPreviewModerated {
            channel_id: channel(4),
            message_id: message_id(9),
        },
        LinkPreviewEvent::LinkPreviewSettings(settings()),
    ];
    let names: Vec<&str> = events.iter().map(event_name).collect();
    assert_eq!(
        names,
        [
            "link_preview_added",
            "link_preview_removed",
            "link_preview_moderated",
            "link_preview_settings"
        ]
    );
    for event in events {
        let frame = serde_json::to_value(ServerMessage::LinkPreview(event)).unwrap();
        let fields: Vec<&String> = frame.as_object().unwrap().keys().collect();
        for word in [
            "state_of", "status", "loading", "pending", "error", "reason", "cause",
        ] {
            assert!(
                fields.iter().all(|field| !field.contains(word)),
                "{frame}: {word}"
            );
        }
    }
    for kind in [
        "link_preview_failed",
        "link_preview_pending",
        "link_preview_loading",
    ] {
        let frame = json!({"type": kind, "channel_id": 4, "message_id": 9});
        assert!(serde_json::from_value::<ServerMessage>(frame).is_err());
    }
    let error = json!({"type": "error", "request_id": null, "error": {"code": "preview_failed"}});
    assert!(only_known(serde_json::from_value::<ServerMessage>(error).unwrap()).is_err());
}

/// The heaviest preview: longest four-byte link, longest address and
/// texts, largest identifiers. `link_preview_added` fits in a frame; a
/// whole message with its preview may not, which the server checks
/// before attaching it (T146). Run with `--nocapture` for the size.
#[test]
fn heaviest_added_preview_fits_in_a_frame() {
    let picture = |side| PreviewPicture {
        id: PreviewPictureId::new("p".repeat(MAX_PREVIEW_PICTURE_ID_CHARS)).unwrap(),
        width: PreviewPixels::new(side).unwrap(),
        height: PreviewPixels::new(side).unwrap(),
    };
    let label = || PreviewLabel::new("😀".repeat(MAX_PREVIEW_LABEL_CHARS)).unwrap();
    let label_63 = "h".repeat(63);
    let host = format!("{0}.{0}.{0}.{1}", label_63, "h".repeat(61));
    assert_eq!(host.len(), MAX_PREVIEW_HOST_CHARS);
    let address = format!("https://{host}/");
    let address = format!(
        "{address}{}",
        "%".repeat(MAX_PREVIEW_ADDRESS_CHARS - address.len())
    );
    let preview = LinkPreview::new(
        PreviewUrl::new(format!(
            "https://a.fr/{}",
            "😀".repeat(MAX_MESSAGE_CHARS - 13)
        ))
        .unwrap(),
        PreviewAddress::new(address).unwrap(),
        PreviewHost::new(host).unwrap(),
        PreviewContent::Page {
            site_name: Some(label()),
            title: PreviewTitle::new("😀".repeat(MAX_PREVIEW_TITLE_CHARS)).unwrap(),
            description: Some(
                PreviewDescription::new("😀".repeat(MAX_PREVIEW_DESCRIPTION_CHARS)).unwrap(),
            ),
            thumbnail: Some(picture(MAX_PREVIEW_THUMBNAIL_PIXELS)),
        },
    )
    .unwrap();
    let frame = ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewAdded {
        channel_id: ChannelId::new(u64::MAX).unwrap(),
        message_id: MessageId::new(u64::MAX).unwrap(),
        preview,
    });
    let bytes = serde_json::to_string(&frame).unwrap().len();
    println!("link_preview_added: {bytes} B, MAX_FRAME_BYTES: {MAX_FRAME_BYTES} B");
    assert!(
        bytes <= MAX_FRAME_BYTES / 2,
        "link_preview_added: {bytes} B"
    );
}
