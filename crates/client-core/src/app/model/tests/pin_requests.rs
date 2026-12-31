//! Pinned messages out of order (F218, F219): requests due while
//! a page is on its way, first page refused, refusal arriving after
//! the next page, list emptied, jump refused, pin line and
//! replaced window, list closed by the call view.

use crate::state::Role;
use disvoice_protocol::{ErrorCode, History, HistoryState, PinnedMessages, ServerMessage};

use super::pins::{
    DONE, MORE, SERVER, chat, list, listed, opened, pins, pins_request, refuse, shown, toggle,
};
use super::{ANNONCES, BOB, DISCUSSION, channel, message, message_id};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Intent, PinIntent};
use crate::app::view::{HistoryView, PinsBody, SideView};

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

fn more(harness: &mut super::Harness) -> Vec<Command> {
    harness.intent(Intent::Pins(PinIntent::More))
}

/// "annonces" list open on [190, 100], with older ones to
/// load.
fn listed_with_more() -> super::Harness {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[190, 100], MORE));
    harness
}

/// F218: an unknown pinned message announced while "older" is
/// on its way: the request goes out on the arrival of that page, not before.
#[test]
fn a_reload_waits_for_the_page_in_flight() {
    let mut harness = listed_with_more();
    assert_eq!(
        pins_request(&more(&mut harness)),
        Some((ANNONCES, Some(100)))
    );
    assert!(pins_request(&harness.message(SERVER, pin(120))).is_none());
    let commands = harness.message(SERVER, pins(ANNONCES, &[60], DONE));
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.message(SERVER, pins(ANNONCES, &[190, 120, 100, 60], DONE));
    assert_eq!(listed(&harness), [190, 120, 100, 60]);
}

/// Twenty announcements before the first page: a single request, on its
/// arrival.
#[test]
fn a_burst_before_the_first_page_asks_once() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    for id in 101..=120 {
        assert!(pins_request(&harness.message(SERVER, pin(id))).is_none());
    }
    let commands = harness.message(SERVER, pins(ANNONCES, &[100], DONE));
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    let commands = harness.message(SERVER, pins(ANNONCES, &[120, 100], DONE));
    assert!(pins_request(&commands).is_none());
}

/// F218: first page refused: the list says it is unavailable,
/// and reopened, it is requested again.
#[test]
fn a_refused_first_page_can_be_asked_again() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    refuse(
        &mut harness,
        Purpose::Pins(channel(ANNONCES), None),
        ErrorCode::Forbidden,
    );
    assert_eq!(list(&harness).body, PinsBody::Unavailable);
    assert!(harness.view().notice.is_some());
    toggle(&mut harness);
    let commands = toggle(&mut harness);
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    assert_eq!(list(&harness).body, PinsBody::Loading);
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    assert_eq!(listed(&harness), [160]);
}

/// "More" refused, the list reopened in the meantime: the request's page,
/// which cannot follow "more", arrives before the refusal and
/// replaces the list; afterwards, nothing is awaited any more.
#[test]
fn a_late_refusal_after_a_newer_first_page() {
    let mut harness = listed_with_more();
    more(&mut harness);
    toggle(&mut harness);
    let commands = toggle(&mut harness);
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.message(SERVER, pins(ANNONCES, &[190, 150], DONE));
    assert_eq!(listed(&harness), [190, 150]);
    let commands = refuse(
        &mut harness,
        Purpose::Pins(channel(ANNONCES), Some(message_id(100))),
        ErrorCode::NotFound,
    );
    assert!(pins_request(&commands).is_none());
    assert_eq!(listed(&harness), [190, 150]);
    assert_eq!(list(&harness).more, HistoryView::Complete);
}

/// Same race, but the request's page could have followed "more":
/// it is attached to it (and ignored), then the refusal says it was
/// misread: the list is requested again, and nothing stays pending.
#[test]
fn a_misread_page_is_asked_again() {
    let mut harness = listed_with_more();
    more(&mut harness);
    toggle(&mut harness);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[60], DONE));
    assert_eq!(list(&harness).body, PinsBody::Loading);
    let commands = refuse(
        &mut harness,
        Purpose::Pins(channel(ANNONCES), Some(message_id(100))),
        ErrorCode::NotFound,
    );
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.message(SERVER, pins(ANNONCES, &[60], DONE));
    assert_eq!(listed(&harness), [60]);
    assert_eq!(list(&harness).more, HistoryView::Complete);
}

/// The loaded pinned messages all unpinned while some remain: the list
/// is requested again instead of saying it is empty.
#[test]
fn an_emptied_list_with_older_pins_asks_again() {
    let mut harness = listed_with_more();
    assert!(pins_request(&harness.message(SERVER, unpin(190))).is_none());
    let commands = harness.message(SERVER, unpin(100));
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    assert_eq!(list(&harness).body, PinsBody::Loading);
    harness.message(SERVER, pins(ANNONCES, &[60], DONE));
    assert_eq!(listed(&harness), [60]);
}

/// F214: a refused jump (`not_found`) requests the list again, so that
/// the vanished pinned message does not stay in it.
#[test]
fn a_refused_jump_asks_the_list_again() {
    let mut harness = listed_with_more();
    harness.intent(Intent::JumpToMessage(channel(ANNONCES), message_id(100)));
    let commands = harness.model.request_answered(
        SERVER,
        Purpose::Jump(channel(ANNONCES), message_id(100)),
        Err(crate::servers::RequestError::Rejected(ErrorCode::NotFound)),
        &harness.states,
    );
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
}

/// F219: the pin line goes away with the window a jump
/// replaces, and does not come back with the latest messages.
#[test]
fn a_jump_takes_the_notices_away() {
    let mut harness = opened(Role::Member);
    harness.message(SERVER, pin(160));
    assert_eq!(shown(&harness, 200).pin.notices, 1);
    harness.intent(Intent::JumpToMessage(channel(ANNONCES), message_id(40)));
    harness.message(
        SERVER,
        ServerMessage::History(History {
            channel_id: channel(ANNONCES),
            messages: (30..=50)
                .rev()
                .map(|id| message(id, ANNONCES, BOB))
                .collect(),
            older: HistoryState::More,
            newer: HistoryState::More,
            reactions: Vec::new(),
            pins: PinnedMessages::default(),
        }),
    );
    assert!(
        chat(&harness)
            .messages
            .iter()
            .all(|shown| shown.pin.notices == 0)
    );
    harness.intent(Intent::BackToLatest);
    harness.message(SERVER, super::pins::page(ANNONCES, (151, 200), MORE));
    assert!(
        chat(&harness)
            .messages
            .iter()
            .all(|shown| shown.pin.notices == 0)
    );
}

/// F183, F218: the call view closes the list and gives the column back to the
/// members.
#[test]
fn the_call_view_closes_the_list() {
    let mut harness = super::call::in_call();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    toggle(&mut harness);
    assert!(matches!(harness.server_view().side, SideView::Pins(_)));
    harness.intent(Intent::OpenCall);
    assert_eq!(harness.server_view().side, SideView::Members);
}
