//! Header button of the pinned list (F218): only when a message that I can
//! read is pinned in the displayed chat, loaded or not.

use crate::state::Role;
use disvoice_protocol::{
    History, HistoryAnchor, HistoryMode, MessageId, PinnedMessages, ServerMessage,
};

use super::history::history_anchor;
use super::pins::{DONE, MORE, SERVER, chat, listed, pins, pins_request, toggle};
use super::{ANNONCES, BOB, DISCUSSION, Harness, channel, message, message_id};
use crate::app::intent::Intent;
use crate::app::view::{PinsButton, SideView};

/// Latest page of a channel, messages 151 to 200, that names these pinned
/// messages.
fn page(channel_id: u64, pinned: &[u64]) -> ServerMessage {
    let ids: Vec<MessageId> = pinned.iter().map(|id| message_id(*id)).collect();
    ServerMessage::History(History {
        channel_id: channel(channel_id),
        messages: (151..=200)
            .rev()
            .map(|id| message(id, channel_id, BOB))
            .collect(),
        older: MORE,
        newer: DONE,
        reactions: Vec::new(),
        pins: PinnedMessages::new(ids).unwrap(),
    })
}

/// "annonces" open, its page not received yet.
fn waiting() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness
}

fn opened(pinned: &[u64]) -> Harness {
    let mut harness = waiting();
    harness.message(SERVER, page(ANNONCES, pinned));
    harness
}

fn button(harness: &Harness) -> PinsButton {
    chat(harness).pins
}

fn pin(id: u64) -> ServerMessage {
    ServerMessage::MessagePinned {
        channel_id: channel(ANNONCES),
        message_id: message_id(id),
    }
}

fn unpin(id: u64) -> ServerMessage {
    ServerMessage::MessageUnpinned {
        channel_id: channel(ANNONCES),
        message_id: message_id(id),
    }
}

fn deleted(id: u64) -> ServerMessage {
    ServerMessage::MessageDeleted {
        channel_id: channel(ANNONCES),
        message_id: message_id(id),
    }
}

/// F218: no button before the first page, nor in a channel without a pinned
/// message; its click, were it to come, opens nothing.
#[test]
fn nothing_pinned_no_button() {
    let harness = waiting();
    assert_eq!(button(&harness), PinsButton::Hidden, "not known yet");
    let mut harness = opened(&[]);
    assert_eq!(button(&harness), PinsButton::Hidden);
    assert!(toggle(&mut harness).is_empty());
    assert_eq!(harness.server_view().side, SideView::Members);
}

/// F218: a pinned message that is not loaded gives the button, and each
/// channel has its own.
#[test]
fn a_pinned_message_out_of_the_window_gives_the_button() {
    let mut harness = opened(&[7]);
    assert_eq!(button(&harness), PinsButton::Closed);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(button(&harness), PinsButton::Hidden);
    harness.message(SERVER, page(DISCUSSION, &[]));
    assert_eq!(button(&harness), PinsButton::Hidden);
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(button(&harness), PinsButton::Closed);
}

/// F218: it appears with the first pin and goes with the last one, unpinned
/// or deleted, out of what is loaded too.
#[test]
fn the_button_follows_the_first_and_the_last_pin() {
    let mut harness = opened(&[]);
    harness.message(SERVER, pin(160));
    assert_eq!(button(&harness), PinsButton::Closed);
    harness.message(SERVER, pin(7));
    harness.message(SERVER, unpin(160));
    assert_eq!(button(&harness), PinsButton::Closed, "message 7 remains");
    harness.message(SERVER, deleted(8));
    assert_eq!(button(&harness), PinsButton::Closed);
    harness.message(SERVER, deleted(7));
    assert_eq!(button(&harness), PinsButton::Hidden);
    harness.message(SERVER, pin(12));
    harness.message(SERVER, unpin(12));
    assert_eq!(button(&harness), PinsButton::Hidden);
}

/// F218: the last pinned message gone while the list is open, the list
/// closes with its button and the members come back; the page that was on
/// its way changes nothing.
#[test]
fn the_open_list_closes_with_its_last_message() {
    for end in [deleted(7), unpin(7)] {
        let mut harness = opened(&[7, 160]);
        toggle(&mut harness);
        harness.message(SERVER, pins(ANNONCES, &[160, 7], DONE));
        harness.message(SERVER, unpin(160));
        assert_eq!(listed(&harness), [7]);
        assert_eq!(button(&harness), PinsButton::Open);
        let commands = harness.message(SERVER, end);
        assert!(pins_request(&commands).is_none());
        assert_eq!(harness.server_view().side, SideView::Members);
        assert_eq!(button(&harness), PinsButton::Hidden);
        harness.message(SERVER, pins(ANNONCES, &[7], DONE));
        assert_eq!(harness.server_view().side, SideView::Members);
    }
}

/// F55, F218: `history_reset` and a changed history setting change what I
/// can read: the page is requested again and says what remains.
#[test]
fn the_button_waits_for_the_page_asked_again() {
    let mut harness = opened(&[7]);
    let mut channels = harness.states.servers[&SERVER].channels().to_vec();
    for info in &mut channels {
        if info.id == channel(ANNONCES) {
            info.history = HistoryMode::Full;
        }
    }
    let changes = [
        ServerMessage::HistoryReset {
            channel_id: channel(ANNONCES),
        },
        ServerMessage::LayoutChanged {
            categories: harness.states.servers[&SERVER].categories().to_vec(),
            channels,
        },
    ];
    for change in changes {
        let commands = harness.message(SERVER, change);
        assert_eq!(
            history_anchor(&commands),
            Some((channel(ANNONCES), HistoryAnchor::Latest))
        );
        assert_eq!(button(&harness), PinsButton::Hidden);
        harness.message(SERVER, page(ANNONCES, &[7]));
        assert_eq!(button(&harness), PinsButton::Closed);
    }
}

/// F55, F218: the history setting of a channel that I do not look at: its
/// page is requested when I open it.
#[test]
fn a_channel_elsewhere_is_asked_again_once_opened() {
    let mut harness = opened(&[7]);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let mut channels = harness.states.servers[&SERVER].channels().to_vec();
    for info in &mut channels {
        info.history = HistoryMode::Full;
    }
    let categories = harness.states.servers[&SERVER].categories().to_vec();
    let change = ServerMessage::LayoutChanged {
        categories,
        channels,
    };
    harness.message(SERVER, change);
    let commands = harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(
        history_anchor(&commands),
        Some((channel(ANNONCES), HistoryAnchor::Latest))
    );
}
