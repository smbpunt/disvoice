//! The heaviest frames of the connection of the music program.

use super::*;

const REQUEST: RequestId = RequestId(u32::MAX);
const STREAM: StreamId = StreamId(u32::MAX);

fn text() -> SourceText {
    SourceText::new(wide(MAX_SOURCE_TEXT_CHARS)).unwrap()
}

fn last_frame() -> MusicFrameIndex {
    MusicFrameIndex::new(MAX_MUSIC_FRAMES).unwrap()
}

fn largest_requests() -> Vec<ToCompanion> {
    let video_id = video("dQw4w9WgXcQ");
    vec![
        ToCompanion::Hello {
            protocol_version: u32::MAX,
            challenge: Challenge::from_bytes([255; 32]),
        },
        ToCompanion::Accepted,
        ToCompanion::Refused {
            reason: CompanionRefusal::UnsupportedVersion,
        },
        ToCompanion::Replaced,
        ToCompanion::Describe {
            request_id: REQUEST,
            video_id: video_id.clone(),
        },
        ToCompanion::Search {
            request_id: REQUEST,
            text: PlaybackSearch::new(wide(MAX_PLAYBACK_SEARCH_CHARS)).unwrap(),
        },
        ToCompanion::List {
            request_id: REQUEST,
            playlist_id: longest_playlist(),
            limit: PlaybackCount::new(MAX_PLAYBACK_QUEUE as u64).unwrap(),
        },
        ToCompanion::Open {
            stream: STREAM,
            video_id,
        },
        ToCompanion::Read {
            stream: STREAM,
            from: last_frame(),
            count: BlockLength::new(MUSIC_BLOCK_FRAMES as u64).unwrap(),
        },
        ToCompanion::Close { stream: STREAM },
    ]
}

#[test]
fn the_requests_to_the_program_fit_in_a_frame() {
    assert_all_fit(&largest_requests(), 10, |message| match message {
        ToCompanion::Hello { .. } => 0,
        ToCompanion::Accepted => 1,
        ToCompanion::Refused { .. } => 2,
        ToCompanion::Replaced => 3,
        ToCompanion::Describe { .. } => 4,
        ToCompanion::Search { .. } => 5,
        ToCompanion::List { .. } => 6,
        ToCompanion::Open { .. } => 7,
        ToCompanion::Read { .. } => 8,
        ToCompanion::Close { .. } => 9,
    });
}

/// The answers whose size changes: 50 entries of a playlist and its name, 5
/// results.
fn largest_lists() -> [FromCompanion; 2] {
    let listed = ListedVideo {
        video_id: video("dQw4w9WgXcQ"),
        title: text(),
        duration_ms: Some(duration(MAX_PLAYBACK_MS)),
    };
    let found = FoundVideo {
        video_id: video("dQw4w9WgXcQ"),
        title: text(),
        channel: text(),
        duration_ms: duration(MAX_PLAYBACK_MS),
    };
    [
        FromCompanion::Listed {
            request_id: REQUEST,
            title: Some(text()),
            videos: ListedVideos::new(vec![listed; PLAYBACK_PAGE_SIZE]).unwrap(),
            total: u32::MAX,
            last: false,
        },
        FromCompanion::Found {
            request_id: REQUEST,
            results: FoundVideos::new(vec![found; PLAYBACK_SEARCH_RESULTS]).unwrap(),
        },
    ]
}

fn largest_answers() -> Vec<FromCompanion> {
    let refused = CompanionFailure::AddressRefused {
        retry_in_ms: longest_wait(),
    };
    vec![
        FromCompanion::Auth(CompanionAuth {
            protocol_version: u32::MAX,
            public_key: PublicKey::from_bytes([255; 32]),
            signature: Signature::from_bytes([255; 64]),
            version: longest_version(),
        }),
        FromCompanion::Status(CompanionHealth::Degraded {
            yt_dlp: Some(longest_version()),
            reason: CompanionFault::YoutubeRefuses {
                retry_in_ms: longest_wait(),
            },
        }),
        FromCompanion::Described {
            request_id: REQUEST,
            title: text(),
            duration_ms: duration(MAX_PLAYBACK_MS),
        },
        FromCompanion::Failed {
            request_id: REQUEST,
            reason: refused,
        },
        FromCompanion::Opened {
            stream: STREAM,
            duration_ms: duration(MAX_MUSIC_MS),
        },
        FromCompanion::End {
            stream: STREAM,
            frames: last_frame(),
        },
        FromCompanion::StreamFailed {
            stream: STREAM,
            reason: refused,
        },
    ]
}

#[test]
fn the_answers_of_the_program_fit_in_a_frame() {
    let lists = largest_lists();
    let page = serde_json::to_string(&lists[0]).unwrap().len();
    assert!(page > MAX_FRAME_BYTES / 2, "{page} bytes: not the heaviest");
    let answers: Vec<_> = largest_answers().into_iter().chain(lists).collect();
    assert_all_fit(&answers, 9, |answer| match answer {
        FromCompanion::Auth(_) => 0,
        FromCompanion::Status(_) => 1,
        FromCompanion::Described { .. } => 2,
        FromCompanion::Found { .. } => 3,
        FromCompanion::Listed { .. } => 4,
        FromCompanion::Failed { .. } => 5,
        FromCompanion::Opened { .. } => 6,
        FromCompanion::End { .. } => 7,
        FromCompanion::StreamFailed { .. } => 8,
    });
}
