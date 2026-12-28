//! Frames added or modified by version 14 (V1.14, music and videos in a
//! voice channel), in their form of version 15: round trip of each new message
//! against a hand-written frame, and frames that must be refused.

use serde_json::{Value, json};

use crate::types::tests_v14::{assert_json, without};
use crate::*;

pub(super) mod events;
mod modified;
pub(super) mod requests;

#[test]
fn constants_of_the_playbacks() {
    assert_eq!((VIDEO_ID_CHARS, MAX_PLAYLIST_ID_CHARS), (11, 64));
    assert_eq!(MAX_PLAYBACK_QUEUE, 200, "F519");
    assert_eq!(MAX_PLAYBACK_MS, 43_200_000, "F519: 12 h");
    assert_eq!(MAX_MUSIC_MS, 21_600_000, "F519: 6 h");
    let search = (MAX_PLAYBACK_SEARCH_CHARS, PLAYBACK_SEARCH_RESULTS);
    assert_eq!(search, (100, 5), "F517");
}

pub(super) fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

pub(super) fn read_client(frame: Value) -> Result<ClientMessage, serde_json::Error> {
    serde_json::from_value::<ClientFrame>(frame).map(|frame| frame.message)
}

pub(super) fn read_server(frame: Value) -> Result<ServerMessage, serde_json::Error> {
    serde_json::from_value(frame)
}
