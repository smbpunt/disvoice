//! Bounds and names of the values.

use super::*;

#[test]
fn numbers_are_bounded() {
    for (value, accepted) in [(0, true), (1_080_000, true), (1_080_001, false)] {
        assert_eq!(accepts::<MusicFrameIndex>(json!(value)), accepted);
    }
    assert_eq!(MAX_MUSIC_FRAMES, 6 * 60 * 60 * 50, "6 h of 20 ms");
    for (value, accepted) in [(0, false), (1, true), (50, true), (51, false)] {
        assert_eq!(accepts::<BlockLength>(json!(value)), accepted, "{value}");
    }
    assert!(accepts::<StreamId>(json!(u32::MAX)));
    assert!(!accepts::<StreamId>(json!(-1)));
}

/// A version comes from outside and ends up on the screen of an admin.
#[test]
fn a_version_is_bounded() {
    for (text, accepted) in [
        ("0.14.0-beta.2".to_owned(), true),
        ("2026.12.20.232815".to_owned(), true),
        ("a".repeat(64), true),
        ("a".repeat(65), false),
        (String::new(), false),
        ("1.0 ".to_owned(), false),
        ("1.0\n".to_owned(), false),
        ("1.0\u{1b}[31m".to_owned(), false),
        ("é".to_owned(), false),
        ("../a".to_owned(), false),
    ] {
        let built = CompanionVersion::new(&*text).is_ok();
        assert_eq!(built, accepted, "{text:?}");
        assert_eq!(accepts::<CompanionVersion>(json!(text)), accepted);
    }
}

/// A title is taken as YouTube gives it, on one line: the server cleans it.
#[test]
fn a_source_text_is_bounded_but_not_cleaned() {
    for (text, accepted) in [
        ("a".to_owned(), true),
        ("😀".repeat(200), true),
        ("  a  b\u{202E} ".to_owned(), true),
        ("a".repeat(201), false),
        (String::new(), false),
        ("   ".to_owned(), false),
        ("a\nb".to_owned(), false),
        ("a\0".to_owned(), false),
    ] {
        assert_eq!(SourceText::new(&*text).is_ok(), accepted, "{text:?}");
        assert_eq!(accepts::<SourceText>(json!(text)), accepted, "{text:?}");
    }
}

#[test]
fn lists_are_bounded() {
    let found = json!({"video_id": VIDEO, "title": "a", "channel": "b", "duration_ms": 1});
    let listed = json!({"video_id": VIDEO, "title": "a", "duration_ms": null});
    assert!(accepts::<FoundVideos>(json!(vec![found.clone(); 5])));
    assert!(!accepts::<FoundVideos>(json!(vec![found.clone(); 6])));
    assert!(accepts::<ListedVideos>(json!(vec![listed.clone(); 50])));
    assert!(!accepts::<ListedVideos>(json!(vec![listed.clone(); 51])));
    assert!(accepts::<FoundVideos>(json!([])) && accepts::<ListedVideos>(json!([])));
    for field in ["video_id", "title", "channel", "duration_ms"] {
        assert!(!accepts::<FoundVideo>(without(&found, field)), "{field}");
    }
    for field in ["video_id", "title", "duration_ms"] {
        assert!(!accepts::<ListedVideo>(without(&listed, field)), "{field}");
    }
}

#[test]
fn reasons_have_these_names() {
    for (failure, name) in [
        (CompanionFailure::NotFound, "not_found"),
        (CompanionFailure::NotPlayable, "not_playable"),
        (CompanionFailure::Live, "live"),
        (CompanionFailure::AdultsOnly, "adults_only"),
        (CompanionFailure::TooLong, "too_long"),
        (CompanionFailure::UnsupportedAudio, "unsupported_audio"),
        (CompanionFailure::YoutubeUnavailable, "youtube_unavailable"),
        (CompanionFailure::Internal, "internal"),
    ] {
        assert_json(failure, json!({"kind": name}));
    }
    for (fault, name) in [
        (CompanionFault::ExtractorMissing, "extractor_missing"),
        (CompanionFault::ExtractorBroken, "extractor_broken"),
        (CompanionFault::UpdateFailed, "update_failed"),
        (CompanionFault::DiskFull, "disk_full"),
    ] {
        assert_json(fault, json!({"kind": name}));
    }
    // F564: a refusal of the address says how long it lasts.
    let retry_in_ms = RetryDelay::new(600_000).unwrap();
    let refused = json!({"kind": "address_refused", "retry_in_ms": 600_000});
    assert_json(
        CompanionFailure::AddressRefused { retry_in_ms },
        refused.clone(),
    );
    let refuses = json!({"kind": "youtube_refuses", "retry_in_ms": 600_000});
    assert_json(
        CompanionFault::YoutubeRefuses { retry_in_ms },
        refuses.clone(),
    );
    assert!(!accepts::<CompanionFailure>(without(
        &refused,
        "retry_in_ms"
    )));
    assert!(!accepts::<CompanionFault>(without(&refuses, "retry_in_ms")));
    for (refusal, name) in [
        (CompanionRefusal::UnsupportedVersion, "unsupported_version"),
        (CompanionRefusal::UnknownKey, "unknown_key"),
        (CompanionRefusal::InvalidSignature, "invalid_signature"),
        (CompanionRefusal::TooManyAttempts, "too_many_attempts"),
    ] {
        assert_json(refusal, json!(name));
    }
}
