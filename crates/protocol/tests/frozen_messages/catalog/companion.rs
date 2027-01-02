//! Messages between the server and the music program, and the blocks of music.

use disvoice_protocol::companion::*;
use disvoice_protocol::*;

use super::Examples;
use super::shared::*;

/// What the server sends to the music program.
pub fn to_companion() -> Examples<ToCompanion> {
    let refused = |reason| ToCompanion::Refused { reason };
    let (request_id, stream) = (REQUEST, StreamId(9));
    vec![
        (
            "",
            ToCompanion::Hello {
                protocol_version: 18,
                challenge: Challenge::from_bytes([0x5c; 32]),
            },
        ),
        ("", ToCompanion::Accepted),
        (
            "unsupported version",
            refused(CompanionRefusal::UnsupportedVersion),
        ),
        ("unknown key", refused(CompanionRefusal::UnknownKey)),
        (
            "invalid signature",
            refused(CompanionRefusal::InvalidSignature),
        ),
        (
            "too many attempts",
            refused(CompanionRefusal::TooManyAttempts),
        ),
        ("", ToCompanion::Replaced),
        (
            "",
            ToCompanion::Describe {
                request_id,
                video_id: text("abcdefghijk"),
            },
        ),
        (
            "",
            ToCompanion::Search {
                request_id,
                text: text("valse"),
            },
        ),
        (
            "",
            ToCompanion::List {
                request_id,
                playlist_id: text("PL0123456789"),
                limit: int(50),
            },
        ),
        (
            "",
            ToCompanion::Open {
                stream,
                video_id: text("abcdefghijk"),
            },
        ),
        (
            "",
            ToCompanion::Read {
                stream,
                from: int(150),
                count: int(50),
            },
        ),
        ("", ToCompanion::Close { stream }),
    ]
}

/// What the music program sends to the server.
pub fn from_companion() -> Examples<FromCompanion> {
    let mut all = answers();
    all.extend(health());
    all.extend(failures());
    all
}

fn answers() -> Examples<FromCompanion> {
    let listed = |title: Option<&str>, last| {
        let video = |duration_ms| ListedVideo {
            video_id: text("abcdefghijk"),
            title: text("Une valse"),
            duration_ms,
        };
        FromCompanion::Listed {
            request_id: REQUEST,
            title: title.map(text),
            videos: list(vec![video(Some(int(212_000))), video(None)]),
            total: 340,
            last,
        }
    };
    vec![
        (
            "",
            FromCompanion::Auth(CompanionAuth {
                protocol_version: 18,
                public_key: PublicKey::from_bytes([0xa1; 32]),
                signature: Signature::from_bytes([0xb2; 64]),
                version: text("0.17.0"),
            }),
        ),
        (
            "",
            FromCompanion::Described {
                request_id: REQUEST,
                title: text("Une valse"),
                duration_ms: int(212_000),
            },
        ),
        (
            "",
            FromCompanion::Found {
                request_id: REQUEST,
                results: list(vec![FoundVideo {
                    video_id: text("abcdefghijk"),
                    title: text("Une valse"),
                    channel: text("Une chaîne"),
                    duration_ms: int(212_000),
                }]),
            },
        ),
        ("first page", listed(Some("Mes valses"), false)),
        ("last page, without title", listed(None, true)),
        (
            "",
            FromCompanion::Opened {
                stream: StreamId(9),
                duration_ms: int(212_000),
            },
        ),
        (
            "",
            FromCompanion::End {
                stream: StreamId(9),
                frames: int(10_600),
            },
        ),
    ]
}

fn health() -> Examples<FromCompanion> {
    let degraded = |yt_dlp: Option<&str>, reason| {
        FromCompanion::Status(CompanionHealth::Degraded {
            yt_dlp: yt_dlp.map(text),
            reason,
        })
    };
    let installed = Some("2026.12.01");
    let retry_in_ms = int(900_000);
    vec![
        (
            "ready",
            FromCompanion::Status(CompanionHealth::Ready {
                yt_dlp: text("2026.12.01"),
            }),
        ),
        (
            "extractor missing",
            degraded(None, CompanionFault::ExtractorMissing),
        ),
        (
            "extractor broken",
            degraded(installed, CompanionFault::ExtractorBroken),
        ),
        (
            "youtube refuses",
            degraded(installed, CompanionFault::YoutubeRefuses { retry_in_ms }),
        ),
        (
            "update failed",
            degraded(installed, CompanionFault::UpdateFailed),
        ),
        ("disk full", degraded(installed, CompanionFault::DiskFull)),
    ]
}

fn failures() -> Examples<FromCompanion> {
    let retry_in_ms = int(900_000);
    let failures = [
        ("not found", CompanionFailure::NotFound),
        ("not playable", CompanionFailure::NotPlayable),
        ("live", CompanionFailure::Live),
        ("adults only", CompanionFailure::AdultsOnly),
        ("too long", CompanionFailure::TooLong),
        ("unsupported audio", CompanionFailure::UnsupportedAudio),
        (
            "address refused",
            CompanionFailure::AddressRefused { retry_in_ms },
        ),
        ("youtube unavailable", CompanionFailure::YoutubeUnavailable),
        ("internal", CompanionFailure::Internal),
    ];
    let failed = failures.map(|(label, reason)| {
        let request_id = REQUEST;
        (label, FromCompanion::Failed { request_id, reason })
    });
    let streams = failures.map(|(label, reason)| {
        let stream = StreamId(9);
        (label, FromCompanion::StreamFailed { stream, reason })
    });
    failed.into_iter().chain(streams).collect()
}

/// Blocks of music, sent in binary.
pub fn blocks() -> Examples<MusicBlock> {
    // First byte: one frame of 20 ms of CELT, in stereo.
    let frame = |bytes: &[u8]| MusicFrame::new([&[0xfc], bytes].concat()).unwrap();
    let block = |from, frames| MusicBlock::new(StreamId(9), int(from), frames).unwrap();
    vec![
        ("one frame", block(0, vec![frame(&[1, 2, 3])])),
        (
            "frames of several sizes",
            block(70_000, vec![frame(&[]), frame(&[7; 300]), frame(&[8, 9])]),
        ),
    ]
}
