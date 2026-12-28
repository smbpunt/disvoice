//! Frames added or modified by version 15 (V1.14, music and videos apart, long
//! queues told by differences), and the heaviest ones of both connections.

use serde_json::{Value, json};

use crate::messages::tests_v14::events::assert_event;
use crate::messages::tests_v14::requests::assert_request;
use crate::messages::tests_v14::{channel, read_client, read_server};
use crate::types::tests_v14::{assert_json, entry, entry_json, without};
use crate::*;

mod largest;

#[test]
fn constants_of_version_fifteen() {
    assert_eq!(PROTOCOL_VERSION, 15);
    assert_eq!((MAX_PLAYBACK_QUEUE, PLAYBACK_PAGE_SIZE), (200, 50), "F519");
    assert_eq!(MAX_YOUTUBE_WAIT_MS, 1_800_000, "F564: 30 minutes");
}

fn entry_id(id: u64) -> PlaybackEntryId {
    PlaybackEntryId::new(id).unwrap()
}

/// F514, F519: a message says once whether it is about the music or about the
/// video; its entries do not.
#[test]
fn a_change_says_which_queue_it_is_about() {
    for (media, name) in [
        (PlaybackMedia::Music, "music"),
        (PlaybackMedia::Video, "video"),
    ] {
        let entries = PlaybackPage::new(vec![entry(8)]).unwrap();
        for (change, written) in [
            (
                PlaybackQueueChange::Added { entries },
                json!({"kind": "added", "entries": [entry_json(8)]}),
            ),
            (
                PlaybackQueueChange::Removed {
                    entry_ids: RemovedEntries::new(vec![entry_id(8)]).unwrap(),
                },
                json!({"kind": "removed", "entry_ids": [8]}),
            ),
            (
                PlaybackQueueChange::Moved {
                    entry_id: entry_id(8),
                    before: None,
                },
                json!({"kind": "moved", "entry_id": 8, "before": null}),
            ),
        ] {
            assert_event(
                PlaybackEvent::PlaybackQueueChanged {
                    channel_id: channel(2),
                    media,
                    change,
                },
                json!({"type": "playback_queue_changed", "channel_id": 2, "media": name,
                       "change": written}),
            );
        }
        assert_event(
            PlaybackEvent::PlaybackChanged {
                channel_id: channel(2),
                media,
                current: None,
            },
            json!({"type": "playback_changed", "channel_id": 2, "media": name,
                   "current": null}),
        );
    }
    // Version 14: a volume for everyone, and the queue whole.
    let before = json!({"type": "playback_queue_changed", "channel_id": 2, "volume": 40,
                        "entries": []});
    assert!(read_server(before).is_err());
}

/// F562: an entry is named by the one it goes before, never by a rank.
#[test]
fn an_entry_is_moved_before_another_one() {
    for (before, written) in [(Some(entry_id(7)), json!(7)), (None, Value::Null)] {
        assert_request(
            PlaybackRequest::MovePlaybackEntry {
                entry_id: entry_id(9),
                before,
            },
            json!({"type": "move_playback_entry", "entry_id": 9, "before": written}),
        );
    }
    for wrong in [
        json!({"request_id": 1, "type": "move_playback_entry", "entry_id": 9, "before": 0}),
        json!({"request_id": 1, "type": "move_playback_entry", "entry_id": 9, "position": 3}),
    ] {
        assert!(read_client(wrong.clone()).is_err(), "{wrong}");
    }
}

/// F218: the history of a channel says which of its messages are pinned.
#[test]
fn a_history_page_says_what_is_pinned() {
    let page = ServerMessage::History(History {
        channel_id: channel(3),
        messages: Vec::new(),
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
        pins: PinnedMessages::new(vec![MessageId::new(9).unwrap()]).unwrap(),
    });
    let frame = json!({"type": "history", "channel_id": 3, "messages": [], "older": "complete",
                       "newer": "complete", "reactions": [], "pins": [9]});
    assert_json(page, frame.clone());
    for field in frame.as_object().unwrap().keys() {
        assert!(read_server(without(&frame, field)).is_err(), "{field}");
    }
}
