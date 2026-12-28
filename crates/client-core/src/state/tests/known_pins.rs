//! Pinned messages of a place that I can read (F218) and what drops them.

use disvoice_protocol::{History, HistoryAnchor, HistoryState, PinnedMessages};

use super::*;

/// Channel 1, whose latest page named message 7, not loaded.
fn paged() -> ServerState {
    let mut state = ServerState::from_welcome(&welcome());
    assert_eq!(state.place_pins(id(1)), PlacePins::Unknown);
    state.history_requested(id(1), HistoryAnchor::Latest);
    state.apply(&ServerMessage::History(History {
        channel_id: id(1),
        messages: vec![message(40, 1, 2)],
        older: HistoryState::More,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
        pins: PinnedMessages::new(vec![id(7)]).unwrap(),
    }));
    state
}

/// F218: the last pinned message deleted out of what is loaded leaves none.
#[test]
fn the_last_pinned_message_deleted_out_of_the_window_leaves_none() {
    let mut state = paged();
    assert_eq!(state.place_pins(id(1)), PlacePins::Any);
    assert_eq!(state.place_pins(id(2)), PlacePins::Unknown);
    state.apply(&ServerMessage::MessageDeleted {
        channel_id: id(1),
        message_id: id(7),
    });
    assert_eq!(state.place_pins(id(1)), PlacePins::Nothing);
}

/// F55: the history setting of a channel decides what I can read there.
/// Changed, its messages and its pinned ones are dropped; any other change
/// of the layout keeps them.
#[test]
fn a_changed_history_setting_drops_what_was_read() {
    let mut state = paged();
    let mut layout = |changed: ChannelInfo| {
        state.apply(&ServerMessage::LayoutChanged {
            categories: Vec::new(),
            channels: vec![changed, channel(2)],
        });
        (state.place_pins(id(1)), state.messages(id(1)).len())
    };
    let moved = ChannelInfo {
        position: Position(9),
        ..channel(1)
    };
    assert_eq!(layout(moved), (PlacePins::Any, 1));
    let full = ChannelInfo {
        history: HistoryMode::Full,
        ..channel(1)
    };
    assert_eq!(layout(full), (PlacePins::Unknown, 0));
}
