//! The heaviest frames of version 14 fit in a WebSocket frame.

use super::*;
use crate::companion::{
    FoundVideo, FoundVideos, FromCompanion, ListedVideo, ListedVideos, SourceText,
};
use crate::types::tests_v14::{duration, video};

/// Text of `count` four-byte characters: what JSON writes the longest among
/// those a title accepts.
fn wide(count: usize) -> String {
    "😀".repeat(count)
}

fn size<T: serde::Serialize>(message: &T) -> usize {
    serde_json::to_string(message).unwrap().len()
}

/// F519: 49 entries that wait, each with the longest title and nickname.
#[test]
fn a_full_queue_fits_in_a_frame() {
    let entry = |n: u64| PlaybackEntry {
        entry_id: PlaybackEntryId::new(u64::MAX - n).unwrap(),
        media: PlaybackMedia::Music,
        video_id: video("dQw4w9WgXcQ"),
        title: PreviewTitle::new(wide(MAX_PREVIEW_TITLE_CHARS)).unwrap(),
        requester: PlaybackRequester {
            user_id: UserId::new(u64::MAX).unwrap(),
            nickname: Nickname::new(wide(MAX_NICKNAME_CHARS)).unwrap(),
        },
        duration_ms: Some(duration(MAX_PLAYBACK_MS)),
    };
    let queue = ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
        channel_id: channel(u64::MAX),
        volume: PlaybackVolume::default(),
        entries: PlaybackQueue::new((0..49).map(entry).collect()).unwrap(),
    });
    let size = size(&queue);
    assert!(size > MAX_FRAME_BYTES / 2, "{size} bytes");
    assert!(size <= MAX_FRAME_BYTES, "{size} bytes");
}

/// The longest answers of the music program.
#[test]
fn the_answers_of_the_program_fit_in_a_frame() {
    let text = || SourceText::new(wide(MAX_SOURCE_TEXT_CHARS)).unwrap();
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
    for answer in [
        FromCompanion::Listed {
            request_id: RequestId(u32::MAX),
            videos: ListedVideos::new(vec![listed; MAX_PLAYBACK_QUEUE]).unwrap(),
            total: u32::MAX,
        },
        FromCompanion::Found {
            request_id: RequestId(u32::MAX),
            results: FoundVideos::new(vec![found; PLAYBACK_SEARCH_RESULTS]).unwrap(),
        },
    ] {
        let size = size(&answer);
        assert!(size <= MAX_FRAME_BYTES, "{size} bytes");
    }
}
