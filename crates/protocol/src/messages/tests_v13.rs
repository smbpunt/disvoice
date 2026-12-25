//! Frames added or modified by version 13 (V1.13, theme of the server):
//! round trip of each new message against a hand-written frame, and frames
//! that must be refused.

use serde_json::{Value, json};

use super::tests::server_messages::all_server_messages;
use crate::*;

#[test]
fn constants_of_version_thirteen() {
    assert_eq!(PROTOCOL_VERSION, 13);
    assert_eq!(
        (THEME_ID_BYTES, MAX_THEME_BYTES),
        (16, 16_384),
        "identifier and values"
    );
    assert_eq!(
        (MAX_THEME_BACKGROUND_BYTES, MAX_THEME_BACKGROUND_PIXELS),
        (1_048_576, 2_560),
        "background image"
    );
}

fn read_client(frame: Value) -> Result<ClientMessage, serde_json::Error> {
    serde_json::from_value::<ClientFrame>(frame).map(|frame| frame.message)
}

fn read_server(frame: Value) -> Result<ServerMessage, serde_json::Error> {
    serde_json::from_value(frame)
}

/// The request gives this hand-written frame, and the frame reads back as
/// the request.
fn assert_client(message: ClientMessage, expected: Value) {
    let frame = ClientFrame {
        request_id: RequestId(1),
        message: message.clone(),
    };
    assert_eq!(serde_json::to_value(&frame).unwrap(), expected);
    assert_eq!(read_client(expected).unwrap(), message);
}

/// Same for a message of the server.
fn assert_server(message: ThemeEvent, expected: Value) {
    let message = ServerMessage::Theme(message);
    assert_eq!(serde_json::to_value(&message).unwrap(), expected);
    assert_eq!(read_server(expected).unwrap(), message);
}

fn values(text: &str) -> ThemeValues {
    ThemeValues::new(text).unwrap()
}

#[test]
fn requests() {
    for (background, written) in [
        (Some(UploadId::new(8).unwrap()), json!(8)),
        (None, Value::Null),
    ] {
        assert_client(
            ClientMessage::Theme(ThemeRequest::SetServerTheme {
                values: values("format = 1\n"),
                background,
            }),
            json!({"request_id": 1, "type": "set_server_theme", "values": "format = 1\n",
                   "background": written}),
        );
    }
    assert_client(
        ClientMessage::Theme(ThemeRequest::RemoveServerTheme),
        json!({"request_id": 1, "type": "remove_server_theme"}),
    );
    assert_client(
        ClientMessage::Theme(ThemeRequest::FetchServerTheme),
        json!({"request_id": 1, "type": "fetch_server_theme"}),
    );
}

#[test]
fn events() {
    let id = ThemeId::from_bytes([0x5c; 16]);
    let theme = ServerTheme {
        id,
        values: values("format = 1\n"),
        background: Some(ThemeBackground {
            size: BackgroundSize::new(900).unwrap(),
            format: BackgroundFormat::Png,
            dimensions: BackgroundDimensions::new(640, 360).unwrap(),
        }),
    };
    assert_server(
        ThemeEvent::ServerTheme {
            request_id: RequestId(4),
            theme: Some(theme),
        },
        json!({"type": "server_theme", "request_id": 4,
               "theme": {"id": "5c".repeat(16), "values": "format = 1\n",
                         "background": {"size": 900, "format": "png",
                                        "width": 640, "height": 360}}}),
    );
    assert_server(
        ThemeEvent::ServerTheme {
            request_id: RequestId(4),
            theme: None,
        },
        json!({"type": "server_theme", "request_id": 4, "theme": null}),
    );
    for (theme, written) in [(Some(id), json!("5c".repeat(16))), (None, Value::Null)] {
        assert_server(
            ThemeEvent::ServerThemeChanged { theme },
            json!({"type": "server_theme_changed", "theme": written}),
        );
    }
}

#[test]
fn hostile_requests_are_refused() {
    let request = |values: Value, background: Value| {
        read_client(
            json!({"request_id": 1, "type": "set_server_theme", "values": values,
                           "background": background}),
        )
    };
    assert!(request(json!("a"), json!(8)).is_ok());
    for values in [
        json!(""),
        json!("a".repeat(MAX_THEME_BYTES + 1)),
        json!("é".repeat(MAX_THEME_BYTES / 2 + 1)),
        json!("a\u{1b}[31m"),
        Value::Null,
        json!({"format": 1}),
    ] {
        assert!(request(values.clone(), Value::Null).is_err(), "{values}");
    }
    for background in [json!(0), json!(-1), json!("8"), json!([8])] {
        assert!(
            request(json!("a"), background.clone()).is_err(),
            "{background}"
        );
    }
}

/// A field that can be `null` must be there.
#[test]
fn absent_fields_are_refused() {
    let absent = json!({"request_id": 1, "type": "set_server_theme", "values": "a"});
    assert!(read_client(absent).is_err());
    let absent = json!({"request_id": 1, "type": "set_server_theme", "background": null});
    assert!(read_client(absent).is_err());
    assert!(read_server(json!({"type": "server_theme", "request_id": 4})).is_err());
    assert!(read_server(json!({"type": "server_theme", "theme": null})).is_err());
    assert!(read_server(json!({"type": "server_theme_changed"})).is_err());
    let malformed = json!({"type": "server_theme_changed", "theme": "5c".repeat(15)});
    assert!(read_server(malformed).is_err());
}

/// The snapshot names the theme and carries nothing else of it.
#[test]
fn the_snapshot_carries_the_identifier() {
    let refreshed = all_server_messages()
        .into_iter()
        .find(|message| matches!(message, ServerMessage::ViewRefreshed { .. }))
        .unwrap();
    let frame = serde_json::to_value(&refreshed).unwrap();
    assert_eq!(frame["server"]["theme"], json!("07".repeat(16)));
    let with = |theme: Value| {
        let mut frame = frame.clone();
        frame["server"]["theme"] = theme;
        read_server(frame)
    };
    let ServerMessage::ViewRefreshed { server } = with(Value::Null).unwrap() else {
        unreachable!()
    };
    assert_eq!(server.theme, None);
    for wrong in [
        json!("07"),
        json!(""),
        json!(7),
        json!({"id": "07".repeat(16)}),
    ] {
        assert!(with(wrong.clone()).is_err(), "{wrong}");
    }
    let mut absent = frame.clone();
    absent["server"].as_object_mut().unwrap().remove("theme");
    assert!(read_server(absent).is_err());
}

#[test]
fn errors() {
    for (error, code) in [
        (ErrorCode::InvalidTheme, "invalid_theme"),
        (ErrorCode::BackgroundTooLarge, "background_too_large"),
    ] {
        assert_eq!(serde_json::to_value(&error).unwrap(), json!({"code": code}));
        assert_eq!(
            serde_json::from_value::<ErrorCode>(json!({"code": code})).unwrap(),
            error
        );
    }
}

/// The heaviest values, each of their bytes escaped, fit in a frame in both
/// directions.
#[test]
fn the_heaviest_theme_fits_in_a_frame() {
    for escaped in ["\"", "\\", "\n", "\t"] {
        let values = values(&escaped.repeat(MAX_THEME_BYTES));
        let request = ClientFrame {
            request_id: RequestId(u32::MAX),
            message: ClientMessage::Theme(ThemeRequest::SetServerTheme {
                values: values.clone(),
                background: UploadId::new(i64::MAX.unsigned_abs()).ok(),
            }),
        };
        let answer = ServerMessage::Theme(ThemeEvent::ServerTheme {
            request_id: RequestId(u32::MAX),
            theme: Some(ServerTheme {
                id: ThemeId::from_bytes([0xff; 16]),
                values,
                background: Some(ThemeBackground {
                    size: BackgroundSize::new(MAX_THEME_BACKGROUND_BYTES).unwrap(),
                    format: BackgroundFormat::Jpeg,
                    dimensions: BackgroundDimensions::new(2_560, 1_440).unwrap(),
                }),
            }),
        });
        for json in [
            serde_json::to_string(&request).unwrap(),
            serde_json::to_string(&answer).unwrap(),
        ] {
            assert!(json.len() > 2 * MAX_THEME_BYTES, "not escaped");
            assert!(json.len() <= MAX_FRAME_BYTES, "{} bytes", json.len());
        }
    }
}

mod uploads {
    //! The background image announced by `begin_upload`.

    use super::*;

    fn begin(target: &str, kind: Value, thumbnail_size: Value) -> Value {
        json!({"request_id": 1, "type": "begin_upload", "target": {"kind": target},
               "file": {"name": "fond.jpg", "size": 5000, "kind": kind,
                        "thumbnail_size": thumbnail_size}})
    }

    fn image(format: &str, width: u64, height: u64) -> Value {
        json!({"type": "image", "format": format, "width": width, "height": height})
    }

    fn spec(size: u64, content: UploadContent) -> UploadSpec {
        UploadSpec {
            name: FileName::new("fond.jpg").unwrap(),
            size: FileSize::new(size).unwrap(),
            content,
        }
    }

    fn background(format: BackgroundFormat, width: u64, height: u64) -> UploadContent {
        UploadContent::Background {
            format,
            dimensions: BackgroundDimensions::new(width, height).unwrap(),
        }
    }

    #[test]
    fn a_background_has_this_shape() {
        for (format, word) in [
            (BackgroundFormat::Png, "png"),
            (BackgroundFormat::Jpeg, "jpeg"),
        ] {
            let file = spec(5000, background(format, 2_560, 1));
            assert_eq!(file.content.thumbnail_size(), None);
            let request = BeginUpload::new(UploadTarget::ThemeBackground, file).unwrap();
            assert_client(
                ClientMessage::Files(FileRequest::BeginUpload(request)),
                begin("theme_background", image(word, 2_560, 1), Value::Null),
            );
        }
    }

    /// Sides of 0 or above 2,560, too large a surface, other formats, a thumbnail, or a file that
    /// is no image.
    #[test]
    fn hostile_backgrounds_are_refused() {
        let accepted = |kind: Value, thumbnail: Value| {
            read_client(begin("theme_background", kind, thumbnail)).is_ok()
        };
        for (width, height, expected) in [
            (1, 1, true),
            (2_560, 1_440, true),
            (1_920, 1_920, true),
            // Each side fits, the surface does not.
            (2_560, 1_441, false),
            (2_560, 2_560, false),
            (0, 1, false),
            (1, 0, false),
            (2_561, 1, false),
            (1, 2_561, false),
        ] {
            let kind = image("png", width, height);
            assert_eq!(accepted(kind, Value::Null), expected, "{width} x {height}");
        }
        assert!(!accepted(image("webp", 10, 10), Value::Null));
        assert!(!accepted(image("gif", 10, 10), Value::Null));
        assert!(!accepted(image("png", 10, 10), json!(100)));
        assert!(!accepted(json!({"type": "file"}), Value::Null));
    }

    /// Too heavy is not malformed: the server says `background_too_large`.
    #[test]
    fn a_heavy_background_can_be_announced() {
        let mut frame = begin("theme_background", image("png", 10, 10), Value::Null);
        frame["file"]["size"] = json!(MAX_THEME_BACKGROUND_BYTES + 1);
        assert!(read_client(frame).is_ok());
    }

    /// Each content goes with its own targets, and with no other.
    #[test]
    fn a_target_takes_only_its_content() {
        let targets = [
            UploadTarget::Channel {
                channel_id: ChannelId::new(2).unwrap(),
            },
            UploadTarget::GifLibrary,
            UploadTarget::Avatar,
            UploadTarget::ServerPhoto,
            UploadTarget::ThemeBackground,
        ];
        let picture = UploadContent::Image {
            format: ImageFormat::Gif,
            width: PixelSize::new(10).unwrap(),
            height: PixelSize::new(10).unwrap(),
            thumbnail_size: ThumbnailSize::new(10).unwrap(),
        };
        let avatar = UploadContent::Avatar {
            format: AvatarFormat::Png,
            side: AvatarPixels::new(10).unwrap(),
        };
        let background = background(BackgroundFormat::Png, 10, 10);
        for (content, expected) in [
            (UploadContent::File, [true, true, false, false, false]),
            (picture, [true, true, false, false, false]),
            (avatar, [false, false, true, true, false]),
            (background, [false, false, false, false, true]),
        ] {
            let accepted =
                targets.map(|target| BeginUpload::new(target, spec(10, content)).is_ok());
            assert_eq!(accepted, expected, "{content:?}");
        }
    }
}
