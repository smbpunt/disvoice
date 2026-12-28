use disvoice_protocol::{HistoryAnchor, HistoryState, MessageId, PinState, PinnedMessages};

use super::super::super::window::Page;
use super::super::ChannelChat;

fn ids(values: &[u64]) -> Vec<MessageId> {
    values
        .iter()
        .map(|value| MessageId::new(*value).unwrap())
        .collect()
}

fn id(value: u64) -> MessageId {
    ids(&[value])[0]
}

fn named(chat: &mut ChannelChat, pins: &[u64]) {
    chat.pins_named(&PinnedMessages::new(ids(pins)).unwrap());
}

/// Chat whose latest page named these pinned messages, none of them loaded.
fn chat(pins: &[u64]) -> ChannelChat {
    let mut chat = ChannelChat::default();
    chat.requested(HistoryAnchor::Latest);
    named(&mut chat, pins);
    chat.page_received(Page {
        messages: &[],
        older: HistoryState::More,
        newer: HistoryState::Complete,
    });
    chat
}

fn known(chat: &ChannelChat) -> Option<Vec<u64>> {
    let readable = chat.pins.readable.as_ref()?;
    Some(readable.iter().map(|id| id.get()).collect())
}

/// F218: nothing is known before the first page, not even by an event.
#[test]
fn nothing_is_known_before_a_page() {
    let mut chat = ChannelChat::default();
    chat.pin_changed(id(4), PinState::Pinned);
    assert_eq!(known(&chat), None);
    chat.requested(HistoryAnchor::Latest);
    assert_eq!(known(&chat), None);
    named(&mut chat, &[]);
    assert_eq!(known(&chat), Some(vec![]));
}

/// F218: pins, unpins and deletions are followed, on messages that are not
/// loaded too, down to the last one.
#[test]
fn changes_are_followed_out_of_what_is_loaded() {
    let mut chat = chat(&[7, 40]);
    assert_eq!(known(&chat), Some(vec![7, 40]));
    chat.pin_changed(id(12), PinState::Pinned);
    chat.pin_changed(id(40), PinState::Unpinned);
    chat.deleted(id(9));
    assert_eq!(known(&chat), Some(vec![7, 12]));
    chat.deleted(id(12));
    chat.deleted(id(7));
    assert_eq!(known(&chat), Some(vec![]));
}

/// A page read before a change announced since its request does not undo it,
/// not even when another request, refused later, left in between.
#[test]
fn a_page_does_not_undo_what_was_announced_since_its_request() {
    let mut chat = chat(&[7, 40]);
    chat.requested(HistoryAnchor::Before {
        message_id: id(100),
    });
    chat.pin_changed(id(12), PinState::Pinned);
    chat.pin_changed(id(40), PinState::Unpinned);
    chat.deleted(id(7));
    chat.requested(HistoryAnchor::Around { message_id: id(3) });
    named(&mut chat, &[7, 40]);
    assert_eq!(known(&chat), Some(vec![12]));
    chat.requested(HistoryAnchor::Before { message_id: id(50) });
    named(&mut chat, &[12, 30]);
    assert_eq!(known(&chat), Some(vec![12, 30]));
}

/// A deletion is for good: the pin announced after it, by another request,
/// is not an unreachable message kept by the button.
#[test]
fn a_deleted_message_is_never_pinned_again() {
    let mut chat = chat(&[7]);
    chat.deleted(id(7));
    chat.pin_changed(id(7), PinState::Pinned);
    assert_eq!(known(&chat), Some(vec![]));
}

/// F55: `history_reset` changes what I can read: nothing is known until the
/// page requested again, and a late one is ignored.
#[test]
fn a_reset_forgets_everything_until_the_next_request() {
    let mut chat = chat(&[7]);
    chat.reset_window();
    assert_eq!(known(&chat), None);
    named(&mut chat, &[7]);
    assert_eq!(known(&chat), None);
    chat.requested(HistoryAnchor::Latest);
    named(&mut chat, &[]);
    assert_eq!(known(&chat), Some(vec![]));
}
