//! Frames added or modified by version 14 (V1.14, music and videos in a
//! voice channel): round trip of each new message against a hand-written
//! frame, and frames that must be refused.

use serde_json::{Value, json};

use crate::types::tests_v14::{assert_json, without};
use crate::*;

mod events;
mod largest;
mod modified;
mod requests;

#[test]
fn constants_of_version_fourteen() {
    assert_eq!(PROTOCOL_VERSION, 14);
    assert_eq!((VIDEO_ID_CHARS, MAX_PLAYLIST_ID_CHARS), (11, 64));
    assert_eq!(MAX_PLAYBACK_QUEUE, 50, "F519");
    assert_eq!(MAX_PLAYBACK_MS, 43_200_000, "F519: 12 h");
    assert_eq!(MAX_MUSIC_MS, 21_600_000, "F519: 6 h");
    assert_eq!(MAX_PLAYBACK_VOLUME, 100, "F526");
    let search = (MAX_PLAYBACK_SEARCH_CHARS, PLAYBACK_SEARCH_RESULTS);
    assert_eq!(search, (100, 5), "F517");
}

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn read_client(frame: Value) -> Result<ClientMessage, serde_json::Error> {
    serde_json::from_value::<ClientFrame>(frame).map(|frame| frame.message)
}

fn read_server(frame: Value) -> Result<ServerMessage, serde_json::Error> {
    serde_json::from_value(frame)
}
