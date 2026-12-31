//! Version 8 frames as read: messages with their spans and picture, and
//! the frames a server or a client must refuse.

use serde_json::{Value, json};

use super::user;
use crate::*;

fn read_client(value: Value) -> Result<ClientMessage, serde_json::Error> {
    serde_json::from_value::<ClientFrame>(value).map(|frame| frame.message)
}

fn span(start: u64, length: u64, id: u64, nickname: &str) -> MentionSpan {
    MentionSpan {
        start: SpanStart::new(start).unwrap(),
        length: SpanLength::new(length).unwrap(),
        user_id: user(id),
        nickname: Nickname::new(nickname).unwrap(),
    }
}

/// A `message_created` frame whose message has this text, these spans
/// and this quoted text with its spans.
fn created(body: Value, spans: Value, quoted: Value, quoted_spans: Value) -> Value {
    json!({"type": "message_created", "message": {
        "id": 9, "channel_id": 2, "author_id": 1, "author_nickname": "alice",
        "author_avatar": "p1", "author_role": 4, "body": body, "attachments": [], "mention_spans": spans, "kind": "text",
        "created_at": 0, "edited_at": null, "mentions": {"kind": "users", "users": [7]},
        "reply": {"state": "available", "message_id": 4, "author_id": 3,
                  "author_nickname": "bob", "body": quoted, "attachment": "a.png",
                  "mention_spans": quoted_spans, "kind": "text"},
        "pin": "unpinned", "link_preview": null}})
}

fn span_json(start: u64, length: u64) -> Value {
    json!({"start": start, "length": length, "user_id": 7, "nickname": "Bob"})
}

#[test]
fn chat_message_carries_avatar_and_spans() {
    let frame = created(
        json!("salut @bob et @bob"),
        json!([span_json(6, 4), span_json(14, 4)]),
        json!("@bob ?"),
        json!([span_json(0, 4)]),
    );
    let read: ServerMessage = serde_json::from_value(frame.clone()).unwrap();
    let ServerMessage::MessageCreated { message } = &read else {
        panic!("not a message: {read:?}");
    };
    assert_eq!(
        message.author_avatar.as_ref().map(AvatarId::as_str),
        Some("p1")
    );
    let spans = message
        .content
        .as_text()
        .unwrap()
        .mention_spans()
        .as_slice();
    assert_eq!(spans, [span(6, 4, 7, "Bob"), span(14, 4, 7, "Bob")]);
    let Some(Reply::Available { content, .. }) = &message.reply else {
        panic!("no quote");
    };
    assert_eq!(
        content.as_text().unwrap().mention_spans().as_slice(),
        [span(0, 4, 7, "Bob")]
    );
    assert_eq!(serde_json::to_value(&read).unwrap(), frame);
}

/// Spans are counted in code points: `é` is one character.
#[test]
fn spans_count_characters_not_bytes() {
    let body = |text: &str| Some(MessageBody::new(text).unwrap());
    let content = TextContent::new(body("éé@bob"), Vec::new()).unwrap();
    let fits = MentionSpans::new(vec![span(2, 4, 7, "Bob")]).unwrap();
    assert!(content.clone().with_mention_spans(fits).is_ok());
    let beyond = MentionSpans::new(vec![span(3, 4, 7, "Bob")]).unwrap();
    assert!(content.with_mention_spans(beyond).is_err());
}

#[test]
fn invalid_spans_make_the_frame_invalid() {
    let text = json!("@bob @bob");
    let quoted = json!("@bob");
    let none = json!([]);
    let valid = created(
        text.clone(),
        json!([span_json(0, 4), span_json(5, 4)]),
        quoted.clone(),
        json!([span_json(0, 4)]),
    );
    assert!(serde_json::from_value::<ServerMessage>(valid).is_ok());
    let refused = [
        // Beyond the text.
        created(
            text.clone(),
            json!([span_json(5, 5)]),
            quoted.clone(),
            none.clone(),
        ),
        created(
            text.clone(),
            none.clone(),
            quoted.clone(),
            json!([span_json(1, 4)]),
        ),
        // Overlapping, then not sorted.
        created(
            text.clone(),
            json!([span_json(0, 4), span_json(3, 4)]),
            quoted.clone(),
            none.clone(),
        ),
        created(
            text.clone(),
            json!([span_json(5, 4), span_json(0, 4)]),
            quoted.clone(),
            none.clone(),
        ),
        // Length 1, then 0.
        created(
            text.clone(),
            json!([span_json(0, 1)]),
            quoted.clone(),
            none.clone(),
        ),
        created(
            text.clone(),
            json!([span_json(0, 0)]),
            quoted.clone(),
            none.clone(),
        ),
        // Spans without text.
        created(
            json!(null),
            json!([span_json(0, 2)]),
            quoted.clone(),
            none.clone(),
        ),
        created(
            text.clone(),
            none.clone(),
            json!(null),
            json!([span_json(0, 2)]),
        ),
        // `null` instead of a list.
        created(text, Value::Null, quoted, none),
    ];
    for frame in refused {
        assert!(
            serde_json::from_value::<ServerMessage>(frame.clone()).is_err(),
            "{frame}"
        );
    }
}

#[test]
fn author_avatar_and_role_are_required() {
    for field in ["author_avatar", "author_role"] {
        let mut frame = created(json!("a"), json!([]), json!("b"), json!([]));
        frame["message"].as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ServerMessage>(frame).is_err());
    }
}

#[test]
fn link_lists_are_bounded_and_unique() {
    let link = |handle: &str| json!({"site": "github", "handle": handle});
    let set_links = |links: Vec<Value>| {
        read_client(json!({"request_id": 1, "type": "set_links", "links": links}))
    };
    let five: Vec<Value> = (1..=5).map(|n| link(&format!("u{n}"))).collect();
    assert!(set_links(five.clone()).is_ok());
    let mut six = five;
    six.push(link("u6"));
    assert!(set_links(six).is_err());
    assert!(set_links(vec![link("a"), link("a")]).is_err());
    let other_site = json!({"site": "gitlab", "handle": "a"});
    assert!(set_links(vec![link("a"), other_site]).is_ok());
    let unknown_site = json!({"site": "mastodon", "handle": "a"});
    assert!(set_links(vec![unknown_site]).is_err());
    let address = json!({"site": "github", "handle": "github.com/a"});
    assert!(set_links(vec![address]).is_err());
}

#[test]
fn tagline_field_is_required() {
    let tagline = |value: Option<Value>| {
        let mut frame = json!({"request_id": 1, "type": "set_tagline"});
        if let Some(value) = value {
            frame["tagline"] = value;
        }
        read_client(frame)
    };
    assert!(tagline(None).is_err());
    assert!(tagline(Some(Value::Null)).is_ok());
    assert!(tagline(Some(json!("ok"))).is_ok());
    assert!(tagline(Some(json!("deux\nlignes"))).is_err());
}

#[test]
fn profile_fields_are_required() {
    let full = json!({"user_id": 7, "nickname": "Alice", "roles": [4], "protections": [], "status": null,
        "tagline": null, "links": [], "avatar": null, "member_since": 0, "message_count": 0,
        "direct": "available"});
    assert!(serde_json::from_value::<Profile>(full.clone()).is_ok());
    for field in ["status", "tagline", "avatar", "links", "message_count"] {
        let mut without = full.clone();
        without.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<Profile>(without).is_err(),
            "{field}"
        );
    }
    let mut avatar_changed = json!({"type": "avatar_changed", "user_id": 7, "avatar": null});
    assert!(serde_json::from_value::<ServerMessage>(avatar_changed.clone()).is_ok());
    avatar_changed.as_object_mut().unwrap().remove("avatar");
    assert!(serde_json::from_value::<ServerMessage>(avatar_changed).is_err());
}

fn begin_avatar(kind: Value, thumbnail: Value) -> Result<ClientMessage, serde_json::Error> {
    read_client(
        json!({"request_id": 1, "type": "begin_upload", "target": {"kind": "avatar"},
        "file": {"name": "moi.png", "size": 1000, "kind": kind, "thumbnail_size": thumbnail}}),
    )
}

fn square(format: &str, width: u64, height: u64) -> Value {
    json!({"type": "image", "format": format, "width": width, "height": height})
}

#[test]
fn avatar_upload_is_a_square_picture_without_thumbnail() {
    for format in ["png", "jpeg", "webp"] {
        let read = begin_avatar(square(format, 256, 256), Value::Null).unwrap();
        let ClientMessage::Files(FileRequest::BeginUpload(begin)) = read else {
            panic!("not a begin_upload");
        };
        assert_eq!(begin.target(), UploadTarget::Avatar);
        assert!(
            matches!(begin.file().content, UploadContent::Avatar { side, .. } if side.get() == 256)
        );
        assert_eq!(begin.file().content.thumbnail_size(), None);
    }
    assert!(begin_avatar(square("png", 1, 1), Value::Null).is_ok());
    let refused = [
        (square("gif", 64, 64), Value::Null),
        (square("png", 256, 128), Value::Null),
        (square("png", 257, 257), Value::Null),
        (square("png", 64, 64), json!(500)),
        (json!({"type": "file"}), Value::Null),
    ];
    for (kind, thumbnail) in refused {
        assert!(begin_avatar(kind.clone(), thumbnail).is_err(), "{kind}");
    }
}

#[test]
fn avatar_shape_only_for_the_avatar_target() {
    let avatar = UploadSpec {
        name: FileName::new("moi.webp").unwrap(),
        size: FileSize::new(MAX_AVATAR_BYTES).unwrap(),
        content: UploadContent::Avatar {
            format: AvatarFormat::Webp,
            side: AvatarPixels::new(128).unwrap(),
        },
    };
    let channel = UploadTarget::Channel {
        channel_id: ChannelId::new(2).unwrap(),
    };
    assert!(BeginUpload::new(channel, avatar.clone()).is_err());
    assert!(BeginUpload::new(UploadTarget::GifLibrary, avatar.clone()).is_err());
    let file = UploadSpec {
        content: UploadContent::File,
        ..avatar.clone()
    };
    assert!(BeginUpload::new(UploadTarget::Avatar, file).is_err());
    let begin = BeginUpload::new(UploadTarget::Avatar, avatar).unwrap();
    let message = ClientMessage::Files(FileRequest::BeginUpload(begin));
    let frame = ClientFrame {
        request_id: RequestId(1),
        message: message.clone(),
    };
    let value = serde_json::to_value(&frame).unwrap();
    assert_eq!(
        value,
        json!({"request_id": 1, "type": "begin_upload", "target": {"kind": "avatar"},
               "file": {"name": "moi.webp", "size": 262_144, "kind": square("webp", 128, 128),
                        "thumbnail_size": null}})
    );
    assert_eq!(read_client(value).unwrap(), message);
}

/// `mention_spans` is required in the message and in its quote: absent is
/// refused, as `null` is.
#[test]
fn absent_mention_spans_are_refused() {
    let frame = created(json!("@bob"), json!([]), json!("@bob"), json!([]));
    assert!(serde_json::from_value::<ServerMessage>(frame.clone()).is_ok());
    let mut without = frame.clone();
    without["message"]
        .as_object_mut()
        .unwrap()
        .remove("mention_spans");
    assert!(serde_json::from_value::<ServerMessage>(without).is_err());
    let mut without = frame;
    without["message"]["reply"]
        .as_object_mut()
        .unwrap()
        .remove("mention_spans");
    assert!(serde_json::from_value::<ServerMessage>(without).is_err());
}

/// 100 spans on a frame are read, 101 make it invalid, in the message as in
/// its quote.
#[test]
fn a_frame_carries_at_most_100_spans() {
    let text = json!("@b".repeat(MAX_MENTION_SPANS + 1));
    let spans = |count: u64| Value::Array((0..count).map(|n| span_json(n * 2, 2)).collect());
    let max = MAX_MENTION_SPANS as u64;
    let none = json!([]);
    let hundred = created(text.clone(), spans(max), text.clone(), spans(max));
    let read: ServerMessage = serde_json::from_value(hundred).unwrap();
    let ServerMessage::MessageCreated { message } = &read else {
        panic!("not a message: {read:?}");
    };
    assert_eq!(
        message
            .content
            .as_text()
            .unwrap()
            .mention_spans()
            .as_slice()
            .len(),
        100
    );
    for frame in [
        created(text.clone(), spans(max + 1), text.clone(), none.clone()),
        created(text.clone(), none, text.clone(), spans(max + 1)),
    ] {
        assert!(serde_json::from_value::<ServerMessage>(frame).is_err());
    }
}
