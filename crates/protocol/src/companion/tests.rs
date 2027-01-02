//! Connection of the music program: its messages, its values, its proof of
//! key and its frames of music.

use serde_json::{Value, json};

use super::*;
use crate::types::tests_v14::{VIDEO, accepts, assert_json, duration, video, without};
use crate::*;

mod block;
mod values;

/// The message gives this hand-written frame, which reads back as the
/// message; each of its fields is required, and the other direction does
/// not know it.
fn assert_to(message: ToCompanion, expected: Value) {
    assert_json(message, expected.clone());
    for field in expected.as_object().unwrap().keys() {
        let absent = without(&expected, field);
        assert!(!accepts::<ToCompanion>(absent), "{field}");
    }
    assert!(!accepts::<FromCompanion>(expected.clone()), "{expected}");
}

/// Same for a message of the program.
fn assert_from(message: FromCompanion, expected: Value) {
    assert_json(message, expected.clone());
    for field in expected.as_object().unwrap().keys() {
        let absent = without(&expected, field);
        assert!(!accepts::<FromCompanion>(absent), "{field}");
    }
    assert!(!accepts::<ToCompanion>(expected.clone()), "{expected}");
}

fn text(text: &str) -> SourceText {
    SourceText::new(text).unwrap()
}

fn version(text: &str) -> CompanionVersion {
    CompanionVersion::new(text).unwrap()
}

#[test]
fn the_connection() {
    let challenge = Challenge::from_bytes([5; 32]);
    assert_to(
        ToCompanion::Hello {
            protocol_version: 15,
            challenge,
        },
        json!({"type": "hello", "protocol_version": 15,
               "challenge": serde_json::to_value(challenge).unwrap()}),
    );
    assert_to(ToCompanion::Accepted, json!({"type": "accepted"}));
    assert_to(
        ToCompanion::Refused {
            reason: CompanionRefusal::UnknownKey,
        },
        json!({"type": "refused", "reason": "unknown_key"}),
    );
    assert_to(ToCompanion::Replaced, json!({"type": "replaced"}));
    let public_key = PublicKey::from_bytes([1; 32]);
    let signature = Signature::from_bytes([2; 64]);
    assert_from(
        FromCompanion::Auth(CompanionAuth {
            protocol_version: 15,
            public_key,
            signature,
            version: version("0.14.0-beta.2"),
        }),
        json!({"type": "auth", "protocol_version": 15,
               "public_key": serde_json::to_value(public_key).unwrap(),
               "signature": serde_json::to_value(signature).unwrap(),
               "version": "0.14.0-beta.2"}),
    );
}

#[test]
fn requests_of_the_server() {
    let request_id = RequestId(9);
    assert_to(
        ToCompanion::Describe {
            request_id,
            video_id: video(VIDEO),
        },
        json!({"type": "describe", "request_id": 9, "video_id": VIDEO}),
    );
    assert_to(
        ToCompanion::Search {
            request_id,
            text: PlaybackSearch::new("une chanson").unwrap(),
        },
        json!({"type": "search", "request_id": 9, "text": "une chanson"}),
    );
    assert_to(
        ToCompanion::List {
            request_id,
            playlist_id: PlaylistId::new("PLa").unwrap(),
            limit: PlaybackCount::new(200).unwrap(),
        },
        json!({"type": "list", "request_id": 9, "playlist_id": "PLa", "limit": 200}),
    );
    let stream = StreamId(3);
    assert_to(
        ToCompanion::Open {
            stream,
            video_id: video(VIDEO),
        },
        json!({"type": "open", "stream": 3, "video_id": VIDEO}),
    );
    assert_to(
        ToCompanion::Read {
            stream,
            from: MusicFrameIndex::new(500).unwrap(),
            count: BlockLength::new(50).unwrap(),
        },
        json!({"type": "read", "stream": 3, "from": 500, "count": 50}),
    );
    assert_to(
        ToCompanion::Close { stream },
        json!({"type": "close", "stream": 3}),
    );
}

/// F546: what the program says of itself; working without `yt-dlp` cannot be
/// written.
#[test]
fn the_state_of_the_program() {
    let degraded = |yt_dlp| CompanionHealth::Degraded {
        yt_dlp,
        reason: CompanionFault::ExtractorMissing,
    };
    let yt_dlp = || version("2026.12.20.232815");
    for (health, written) in [
        (
            CompanionHealth::Ready { yt_dlp: yt_dlp() },
            json!({"type": "status", "state": "ready", "yt_dlp": "2026.12.20.232815"}),
        ),
        (
            degraded(Some(yt_dlp())),
            json!({"type": "status", "state": "degraded", "yt_dlp": "2026.12.20.232815",
                   "reason": {"kind": "extractor_missing"}}),
        ),
        (
            degraded(None),
            json!({"type": "status", "state": "degraded", "yt_dlp": null,
                   "reason": {"kind": "extractor_missing"}}),
        ),
    ] {
        assert_from(FromCompanion::Status(health), written);
    }
    let nothing = json!({"type": "status", "state": "ready", "yt_dlp": null});
    assert!(!accepts::<FromCompanion>(nothing));
}

#[test]
fn answers_of_the_program() {
    let request_id = RequestId(9);
    assert_from(
        FromCompanion::Described {
            request_id,
            title: text("Un titre"),
            duration_ms: duration(212_000),
        },
        json!({"type": "described", "request_id": 9, "title": "Un titre",
               "duration_ms": 212_000}),
    );
    let found = FoundVideo {
        video_id: video(VIDEO),
        title: text("Un titre"),
        channel: text("Une chaîne"),
        duration_ms: duration(212_000),
    };
    assert_from(
        FromCompanion::Found {
            request_id,
            results: FoundVideos::new(vec![found]).unwrap(),
        },
        json!({"type": "found", "request_id": 9, "results": [
            {"video_id": VIDEO, "title": "Un titre", "channel": "Une chaîne",
             "duration_ms": 212_000}]}),
    );
    let listed = |duration_ms| ListedVideo {
        video_id: video(VIDEO),
        title: text("Un titre"),
        duration_ms,
    };
    let videos = vec![listed(Some(duration(212_000))), listed(None)];
    let written = json!([
        {"video_id": VIDEO, "title": "Un titre", "duration_ms": 212_000},
        {"video_id": VIDEO, "title": "Un titre", "duration_ms": null}]);
    // F563: the name of the playlist, when YouTube gives it.
    for (title, last) in [(Some("Une playlist"), false), (None, true)] {
        assert_from(
            FromCompanion::Listed {
                request_id,
                title: title.map(text),
                videos: ListedVideos::new(videos.clone()).unwrap(),
                total: 5_000,
                last,
            },
            json!({"type": "listed", "request_id": 9, "title": title, "total": 5_000,
                   "last": last, "videos": written}),
        );
    }
    assert_from(
        FromCompanion::Failed {
            request_id,
            reason: CompanionFailure::NotFound,
        },
        json!({"type": "failed", "request_id": 9, "reason": {"kind": "not_found"}}),
    );
}

#[test]
fn pieces_of_music() {
    let stream = StreamId(3);
    assert_from(
        FromCompanion::Opened {
            stream,
            duration_ms: duration(212_000),
        },
        json!({"type": "opened", "stream": 3, "duration_ms": 212_000}),
    );
    assert_from(
        FromCompanion::End {
            stream,
            frames: MusicFrameIndex::new(10_600).unwrap(),
        },
        json!({"type": "end", "stream": 3, "frames": 10_600}),
    );
    assert_from(
        FromCompanion::StreamFailed {
            stream,
            reason: CompanionFailure::YoutubeUnavailable,
        },
        json!({"type": "stream_failed", "stream": 3, "reason": {"kind": "youtube_unavailable"}}),
    );
}

/// The program cannot speak like a member, nor a member like the program.
#[test]
fn hostile_messages_of_the_program_are_refused() {
    for wrong in [
        json!({"type": "start_playback", "text_channel_id": 3, "media": "music",
               "target": {"kind": "video", "video_id": VIDEO}}),
        json!({"type": "send_message", "channel_id": 1, "body": "a", "attachments": []}),
        json!({"type": "described", "request_id": 9, "title": "a\nb", "duration_ms": 1}),
        json!({"type": "described", "request_id": 9, "title": "a", "duration_ms": 0}),
        json!({"type": "described", "request_id": -1, "title": "a", "duration_ms": 1}),
        json!({"type": "opened", "stream": 4_294_967_296_u64, "duration_ms": 1}),
        json!({"type": "end", "stream": 3, "frames": 1_080_001}),
        json!({"type": "status", "state": "ready", "yt_dlp": "2026.12.20; rm -rf"}),
        json!({"type": "failed", "request_id": 9, "reason": {"kind": "a"}}),
        json!({"type": "frames"}),
        json!([]),
        Value::Null,
    ] {
        assert!(!accepts::<FromCompanion>(wrong.clone()), "{wrong}");
    }
}

/// F545: the signature covers the challenge, the certificate, the version
/// of the protocol and that of the program: changing any of them changes
/// the signed bytes.
#[test]
fn the_signed_bytes_cover_everything() {
    let challenge = Challenge::from_bytes([5; 32]);
    let payload = |challenge: &Challenge, certificate, protocol, text: &str| {
        companion_auth_payload(challenge, certificate, protocol, &version(text))
    };
    let signed = payload(&challenge, &[6; 32], 15, "0.14.0");
    let mut expected = b"disvoice-music-auth-v1:".to_vec();
    expected.extend([5; 32]);
    expected.extend([6; 32]);
    expected.extend([0, 0, 0, 15]);
    expected.extend(b"0.14.0");
    assert_eq!(signed, expected);
    let other = Challenge::from_bytes([4; 32]);
    for changed in [
        payload(&other, &[6; 32], 15, "0.14.0"),
        payload(&challenge, &[7; 32], 15, "0.14.0"),
        payload(&challenge, &[6; 32], 16, "0.14.0"),
        payload(&challenge, &[6; 32], 15, "0.14.1"),
    ] {
        assert_ne!(signed, changed);
    }
    // Nor is it worth anything for the connection of a member.
    assert!(!signed.starts_with(AUTH_DOMAIN));
    assert!(!AUTH_DOMAIN.starts_with(COMPANION_AUTH_DOMAIN));
}

/// F622: the server stays strict with the program, which is a client of its
/// connection; the program reads a newer reason.
#[test]
fn only_the_program_reads_what_it_does_not_know() {
    let degraded = |kind: &str| json!({"type": "status", "state": "degraded", "yt_dlp": null, "reason": {"kind": kind}});
    assert!(serde_json::from_value::<FromCompanion>(degraded("disk_full")).is_ok());
    assert!(serde_json::from_value::<FromCompanion>(degraded("newer")).is_err());
    let refused = json!({"type": "refused", "reason": "newer"});
    let read = serde_json::from_value::<ToCompanion>(refused).unwrap();
    let reason = CompanionRefusal::Unknown;
    assert_eq!(read, ToCompanion::Refused { reason });
}
