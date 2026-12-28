//! The preview lives with its message (F391): set live, taken away live,
//! brought by the history, ignored for a message that is not loaded.

use disvoice_protocol::{
    ChannelId, History, HistoryAnchor, HistoryState, LinkPreviewEvent, MessageId, PinnedMessages,
    ServerMessage,
};

use super::{id, message, welcome};
use crate::state::ServerState;
use crate::state::preview_fixtures::page;

fn added(channel: u64, message: u64) -> ServerMessage {
    ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewAdded {
        channel_id: id(channel),
        message_id: id(message),
        preview: page("https://exemple.fr/a", "exemple.fr", "Un titre"),
    })
}

fn removed(channel: u64, message: u64) -> ServerMessage {
    ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewRemoved {
        channel_id: id(channel),
        message_id: id(message),
    })
}

fn preview_of(state: &ServerState, channel: u64, message: u64) -> Option<String> {
    let (channel, message): (ChannelId, MessageId) = (id(channel), id(message));
    state
        .messages(channel)
        .into_iter()
        .find(|loaded| loaded.id == message)?
        .link_preview
        .as_ref()
        .map(|preview| preview.url().as_str().to_owned())
}

#[test]
fn a_preview_is_set_then_removed_live() {
    let mut state = ServerState::from_welcome(&welcome());
    state.apply(&ServerMessage::MessageCreated {
        message: message(10, 1, 2),
    });
    assert_eq!(preview_of(&state, 1, 10), None);
    state.apply(&added(1, 10));
    assert_eq!(
        preview_of(&state, 1, 10).as_deref(),
        Some("https://exemple.fr/a")
    );
    // Neither unread nor mention from a preview (F415).
    assert_eq!(state.unread(id(1)), 1);
    state.apply(&removed(1, 10));
    assert_eq!(preview_of(&state, 1, 10), None);
    assert_eq!(state.unread(id(1)), 1);
}

#[test]
fn a_preview_of_a_message_not_loaded_is_ignored() {
    let mut state = ServerState::from_welcome(&welcome());
    let before = state.clone();
    state.apply(&added(1, 10));
    state.apply(&added(99, 10));
    assert_eq!(state, before, "no message and no channel created");
}

#[test]
fn the_history_brings_each_message_with_its_preview() {
    let mut state = ServerState::from_welcome(&welcome());
    let mut carried = message(10, 1, 2);
    carried.link_preview = Some(page("https://exemple.fr/a", "exemple.fr", "Un titre"));
    state.history_requested(id(1), HistoryAnchor::Latest);
    state.apply(&ServerMessage::History(History {
        channel_id: id(1),
        messages: vec![carried],
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
        pins: PinnedMessages::default(),
    }));
    assert_eq!(
        preview_of(&state, 1, 10).as_deref(),
        Some("https://exemple.fr/a")
    );
}
