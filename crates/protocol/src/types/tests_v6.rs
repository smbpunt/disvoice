//! Bounds of the types added by version 6 (V1.6): each one is tried just
//! inside and just outside, by construction and by deserialization.

use serde_json::json;

use crate::*;

/// Unreadable, or holding something unknown to this version (F622).
fn rejects<T: serde::de::DeserializeOwned + serde::Serialize>(value: serde_json::Value) -> bool {
    !serde_json::from_value::<T>(value).is_ok_and(|read| only_known(read).is_ok())
}

fn file_id(id: u64) -> FileId {
    FileId::new(id).unwrap()
}

fn upload_id(id: u64) -> UploadId {
    UploadId::new(id).unwrap()
}

fn attachment(id: u64) -> Attachment {
    Attachment {
        id: file_id(id),
        name: FileName::new(format!("f{id}.bin")).unwrap(),
        size: FileSize::new(10).unwrap(),
        kind: FileKind::File,
    }
}

fn body() -> MessageBody {
    MessageBody::new("texte").unwrap()
}

#[test]
fn file_name_bounds() {
    assert!(FileName::new("é".repeat(255)).is_ok());
    assert!(FileName::new("é".repeat(256)).is_err());
    assert!(FileName::new("").is_err());
    assert!(FileName::new("capture écran (1).png").is_ok());
    assert!(FileName::new("...").is_ok());
    assert!(FileName::new("a..b").is_ok());
    assert!(FileName::new(".gitignore").is_ok());
    assert!(rejects::<FileName>(json!("x".repeat(256))));
    assert!(serde_json::from_value::<FileName>(json!("x".repeat(255))).is_ok());
}

#[test]
fn file_name_refuses_paths_and_control_characters() {
    for separator in ["a/b", "a\\b", "../x", "C:\\x", "/", "\\"] {
        assert_eq!(
            FileName::new(separator),
            Err(ValidationError::ForbiddenCharacter { field: "name" }),
            "{separator}"
        );
    }
    for reserved in [".", ".."] {
        assert_eq!(
            FileName::new(reserved),
            Err(ValidationError::ReservedName { field: "name" })
        );
    }
    for control in ["a\nb", "a\rb", "a\tb", "a\u{0}b", "a\u{7f}b", "a\u{1b}b"] {
        assert_eq!(
            FileName::new(control),
            Err(ValidationError::ControlCharacter { field: "name" }),
            "{control:?}"
        );
    }
    assert!(FileName::new(" a.png").is_err());
    assert!(FileName::new("a.png ").is_err());
    assert!(FileName::new("   ").is_err());
}

#[test]
fn gif_id_and_cursor_alphabet_and_lengths() {
    assert!(GifId::new("Abc_-09xyz").is_ok());
    assert!(GifId::new("a".repeat(128)).is_ok());
    assert!(GifId::new("a".repeat(129)).is_err());
    assert!(GifCursor::new("Z".repeat(256)).is_ok());
    assert!(GifCursor::new("Z".repeat(257)).is_err());
    assert!(GifId::new("").is_err());
    assert!(GifCursor::new("").is_err());
    for refused in ["a b", "a.b", "a/b", "é", "a+b", "a=", "a\n", "😀"] {
        assert!(GifId::new(refused).is_err(), "{refused:?}");
        assert!(GifCursor::new(refused).is_err(), "{refused:?}");
    }
    assert_eq!(
        GifId::new("a~"),
        Err(ValidationError::ForbiddenCharacter { field: "gif_id" })
    );
    assert!(rejects::<GifId>(json!("a b")));
    assert!(rejects::<GifCursor>(json!(12)));
}

#[test]
fn gif_name_bounds() {
    assert!(GifName::new("é".repeat(64)).is_ok());
    assert!(GifName::new("é".repeat(65)).is_err());
    assert!(GifName::new("").is_err());
    assert!(GifName::new(" chat").is_err());
    assert!(GifName::new("chat\nqui danse").is_err());
}

#[test]
fn size_bounds() {
    assert!(FileSize::new(0).is_err());
    assert!(FileSize::new(1).is_ok());
    assert!(FileSize::new(MAX_FILE_BYTES).is_ok());
    assert!(FileSize::new(MAX_FILE_BYTES + 1).is_err());
    assert!(ThumbnailSize::new(0).is_err());
    assert!(ThumbnailSize::new(1).is_ok());
    assert!(ThumbnailSize::new(262_144).is_ok());
    assert!(ThumbnailSize::new(262_145).is_err());
    assert!(PixelSize::new(0).is_err());
    assert!(PixelSize::new(1).is_ok());
    assert!(PixelSize::new(32_767).is_ok());
    assert!(PixelSize::new(32_768).is_err());
    assert!(MaxFileSize::new(1024 * 1024 - 1).is_err());
    assert!(MaxFileSize::new(1024 * 1024).is_ok());
    assert!(MaxFileSize::new(1024 * 1024 * 1024).is_ok());
    assert!(MaxFileSize::new(1024 * 1024 * 1024 + 1).is_err());
    assert_eq!(
        FileLimits::default().max_file_bytes.get(),
        DEFAULT_MAX_FILE_BYTES
    );
    assert!(rejects::<FileSize>(json!(0)));
    assert!(rejects::<FileSize>(json!(-1)));
    assert!(rejects::<PixelSize>(json!(32_768)));
    assert_eq!(
        serde_json::to_value(FileSize::new(42).unwrap()).unwrap(),
        json!(42)
    );
}

#[test]
fn storage_value_bounds() {
    assert!(Days::new(0).is_err());
    assert!(Days::new(1).is_ok());
    assert!(Days::new(3_650).is_ok());
    assert!(Days::new(3_651).is_err());
    assert!(Percent::new(0).is_ok());
    assert!(Percent::new(100).is_ok());
    assert!(Percent::new(101).is_err());
    assert!(QuotaBytes::new(0).is_err());
    assert!(QuotaBytes::new(1).is_ok());
    assert!(QuotaBytes::new(u64::MAX).is_ok());
    assert!(rejects::<QuotaBytes>(json!(0)));
    assert!(rejects::<Days>(json!(3_651)));
}

#[test]
fn attachment_ids_are_bounded_and_unique() {
    let ids = |n: u64| (1..=n).map(upload_id).collect::<Vec<_>>();
    assert!(UploadIds::new(ids(5)).is_ok());
    assert!(UploadIds::new(ids(6)).is_err());
    assert_eq!(
        FileIds::new(vec![file_id(3), file_id(3)]),
        Err(ValidationError::Duplicate {
            field: "attachments"
        })
    );
    let ordered = UploadIds::new(vec![upload_id(3), upload_id(1)]).unwrap();
    assert_eq!(ordered.as_slice(), &[upload_id(3), upload_id(1)]);
    assert!(rejects::<UploadIds>(json!([1, 2, 3, 4, 5, 6])));
    assert!(rejects::<FileIds>(json!([0])));
}

#[test]
fn message_content_needs_text_or_a_file() {
    assert_eq!(
        TextContent::new(None, Vec::new()),
        Err(ValidationError::Inconsistent { field: "body" })
    );
    assert!(TextContent::new(Some(body()), Vec::new()).is_ok());
    assert!(TextContent::new(None, vec![attachment(1)]).is_ok());
    assert!(TextContent::new(None, (1..=5).map(attachment).collect()).is_ok());
    assert!(TextContent::new(Some(body()), (1..=6).map(attachment).collect()).is_err());
    assert!(TextContent::new(None, vec![attachment(1), attachment(1)]).is_err());
    assert_eq!(
        OutgoingContent::new(None, UploadIds::default()),
        Err(ValidationError::Inconsistent { field: "body" })
    );
    let uploads = UploadIds::new(vec![upload_id(1)]).unwrap();
    assert!(OutgoingContent::new(None, uploads).is_ok());
    assert!(QuotedText::new(None, None).is_err());
    assert!(QuotedText::new(None, Some(FileName::new("a.png").unwrap())).is_ok());
    let stored = TextContent::new(None, vec![attachment(4), attachment(2)]).unwrap();
    let quoted = QuotedContent::of(&stored.into());
    assert_eq!(quoted.as_text().unwrap().body(), None);
    assert_eq!(
        quoted
            .as_text()
            .unwrap()
            .attachment()
            .map(|name| name.as_str()),
        Some("f4.bin")
    );
}

#[test]
fn upload_spec_thumbnail_iff_image() {
    let image = json!({"type": "image", "format": "webp", "width": 10, "height": 20});
    let spec = |kind: serde_json::Value, thumbnail: serde_json::Value| json!({"target": {"kind": "channel", "channel_id": 2}, "file": {"name": "a.webp", "size": 100, "kind": kind, "thumbnail_size": thumbnail}});
    let parsed: BeginUpload = serde_json::from_value(spec(image.clone(), json!(50))).unwrap();
    assert_eq!(
        parsed
            .file()
            .content
            .thumbnail_size()
            .map(|size| size.get()),
        Some(50)
    );
    assert!(rejects::<BeginUpload>(spec(image, json!(null))));
    assert!(rejects::<BeginUpload>(spec(
        json!({"type": "file"}),
        json!(50)
    )));
    let file: BeginUpload =
        serde_json::from_value(spec(json!({"type": "file"}), json!(null))).unwrap();
    assert_eq!(file.file().content, UploadContent::File);
    let unknown = json!({"type": "image", "format": "bmp", "width": 1, "height": 1});
    assert!(rejects::<BeginUpload>(spec(unknown, json!(1))));
}

#[test]
fn near_limit_needs_a_share_at_the_threshold() {
    let percent = |p: u64| Some(Percent::new(p).unwrap());
    let at = AlertPercent::DEFAULT;
    assert!(NearLimit::new(percent(79), None, at).is_err());
    assert!(NearLimit::new(percent(80), None, at).is_ok());
    assert!(NearLimit::new(None, percent(80), at).is_ok());
    assert!(NearLimit::new(percent(10), percent(95), at).is_ok());
    assert!(NearLimit::new(percent(79), percent(79), at).is_err());
    assert!(NearLimit::new(None, None, at).is_err());
    let alert =
        |quota, disk| json!({"kind": "near_limit", "quota": quota, "disk": disk, "threshold": 80});
    assert!(rejects::<StorageAlert>(alert(json!(79), json!(null))));
    assert!(rejects::<StorageAlert>(alert(json!(101), json!(null))));
    assert!(serde_json::from_value::<StorageAlert>(alert(json!(null), json!(80))).is_ok());
    let without = json!({"kind": "near_limit", "quota": 85, "disk": null});
    assert!(rejects::<StorageAlert>(without));
}

/// F267: the threshold of the alert goes from 1 to 100 %; the alert is
/// valid from the threshold in force, just below it is not.
#[test]
fn alert_threshold_bounds() {
    assert!(AlertPercent::new(0).is_err());
    assert!(AlertPercent::new(1).is_ok());
    assert!(AlertPercent::new(100).is_ok());
    assert!(AlertPercent::new(101).is_err());
    let percent = |p: u64| Some(Percent::new(p).unwrap());
    let fifty = AlertPercent::new(50).unwrap();
    assert!(NearLimit::new(percent(49), None, fifty).is_err());
    let near = NearLimit::new(percent(50), None, fifty).unwrap();
    assert_eq!(near.threshold(), fifty);
    let alert = |threshold| json!({"kind": "near_limit", "quota": 50, "disk": null, "threshold": threshold});
    assert!(serde_json::from_value::<StorageAlert>(alert(json!(50))).is_ok());
    assert!(rejects::<StorageAlert>(alert(json!(51))));
    assert!(rejects::<StorageAlert>(alert(json!(0))));
    let full = NearLimit::new(percent(100), percent(100), AlertPercent::new(100).unwrap());
    let full = full.unwrap();
    assert_eq!(full.quota().map(Percent::get), Some(100));
    assert_eq!(full.disk().map(Percent::get), Some(100));
    // Carried by every `welcome`: kept small.
    assert!(std::mem::size_of::<StorageAlert>() <= 8);
}

/// Line separators and bidirectional controls make a misleading name: only
/// `FileName` refuses them.
#[test]
fn file_name_refuses_misleading_characters() {
    let misleading = [
        '\u{2028}', '\u{2029}', '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}',
        '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
    ];
    for c in misleading {
        let name = format!("a{c}b.txt");
        assert_eq!(
            FileName::new(name.as_str()),
            Err(ValidationError::ForbiddenCharacter { field: "name" }),
            "{c:?}"
        );
        assert!(rejects::<FileName>(json!(name)), "{c:?}");
        assert!(MessageBody::new(name).is_ok(), "{c:?}");
    }
    for neighbour in ['\u{2027}', '\u{202F}', '\u{2065}', '\u{206A}'] {
        let name = format!("a{neighbour}b.txt");
        assert!(FileName::new(name).is_ok(), "{neighbour:?}");
    }
}

/// Values at the bounds are read, values just outside are refused.
fn check_bounds<T: serde::de::DeserializeOwned + serde::Serialize>(
    inside: &[serde_json::Value],
    outside: &[serde_json::Value],
) {
    for value in inside {
        assert!(!rejects::<T>(value.clone()), "{value}");
    }
    for value in outside {
        assert!(rejects::<T>(value.clone()), "{value}");
    }
}

/// Each bounded value is refused out of its bounds when read from JSON,
/// and accepted at its bounds.
#[test]
fn bounds_hold_on_deserialization() {
    check_bounds::<ThumbnailSize>(&[json!(1), json!(262_144)], &[json!(0), json!(262_145)]);
    check_bounds::<MaxFileSize>(
        &[json!(1_048_576), json!(1_073_741_824)],
        &[json!(1_048_575), json!(1_073_741_825_u64)],
    );
    check_bounds::<Percent>(&[json!(0), json!(100)], &[json!(101)]);
    check_bounds::<Days>(&[json!(1), json!(3_650)], &[json!(0), json!(3_651)]);
    check_bounds::<GifName>(
        &[json!("é".repeat(64))],
        &[json!(""), json!("é".repeat(65))],
    );
    check_bounds::<GifId>(
        &[json!("a"), json!("a".repeat(128))],
        &[json!(""), json!("a".repeat(129))],
    );
    check_bounds::<GifCursor>(
        &[json!("a"), json!("a".repeat(256))],
        &[json!(""), json!("a".repeat(257))],
    );
}
