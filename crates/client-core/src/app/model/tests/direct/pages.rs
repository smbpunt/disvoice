//! Pages of my conversations (F323, F324): the bound of the next page,
//! the relaunch toward announced unread, a first page asked again.

use crate::state::Role;
use disvoice_protocol::{DirectEvent, HistoryState, ServerMessage, UnreadCount};

use super::super::{Harness, ME, welcome};
use super::{BOB_PLACE, SERVER, answer, asked_page, listed, page, place, with_bob};
use crate::app::command::Asked;
use crate::app::intent::{DirectIntent, Intent};
use crate::servers::RequestError;
use crate::state::ServerState;
use crate::state::conversations::fixtures::{group, participant, said};

/// Groups at `places`, all active at the same time.
fn groups(places: &[u64]) -> Vec<disvoice_protocol::Conversation> {
    places
        .iter()
        .map(|place| group(*place, participant(ME, "alice")))
        .collect()
}

/// Connected, with unread of bob's conversation announced by `welcome`
/// and no page answered yet.
fn announced() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Chez nous", Role::Member);
    let mut welcome = welcome("Chez nous", Role::Member);
    welcome.server.unread.push(UnreadCount {
        channel_id: place(BOB_PLACE),
        count: 1,
        mentions: 0,
        everyone_mentions: 0,
        replies: 0,
    });
    let state = ServerState::from_welcome(&welcome);
    harness.states.servers.insert(SERVER, state);
    harness
}

/// F324: a page of groups only moves the bound past them; the relaunch
/// stops once the announced conversation is listed.
#[test]
fn the_relaunch_passes_a_page_of_groups_and_stops_at_the_announced() {
    let mut harness = announced();
    let commands = answer(
        &mut harness,
        Asked::Conversations,
        page(groups(&[60, 61]), HistoryState::More),
    );
    let cursor = asked_page(&commands).flatten().expect("next page");
    assert_eq!(cursor.channel_id, place(60));
    let commands = answer(
        &mut harness,
        Asked::Conversations,
        page(vec![with_bob(500, true)], HistoryState::More),
    );
    assert_eq!(asked_page(&commands), None, "the announced is listed");
}

/// F324: the relaunch stops when the server has nothing more, even if the
/// announced conversation never came.
#[test]
fn the_relaunch_stops_at_the_last_page() {
    let mut harness = announced();
    let commands = answer(
        &mut harness,
        Asked::Conversations,
        page(groups(&[60]), HistoryState::Complete),
    );
    assert_eq!(asked_page(&commands), None);
}

/// F323: "See more" after a page of groups asks the following page, then
/// the one after: the bound always moves.
#[test]
fn see_more_passes_a_page_of_groups() {
    let mut harness = Harness::new();
    harness.connect(1, "Chez nous", Role::Member);
    answer(
        &mut harness,
        Asked::Conversations,
        page(groups(&[60, 61]), HistoryState::More),
    );
    let more = Intent::Direct(DirectIntent::More);
    let first = asked_page(&harness.intent(more.clone())).flatten();
    assert_eq!(first.map(|cursor| cursor.channel_id), Some(place(60)));
    answer(
        &mut harness,
        Asked::Conversations,
        page(groups(&[50, 51]), HistoryState::More),
    );
    let second = asked_page(&harness.intent(more)).flatten();
    assert_eq!(second.map(|cursor| cursor.channel_id), Some(place(50)));
}

/// F323: a message in a place I do not know asks the first page again.
#[test]
fn a_message_from_an_unknown_place_asks_the_first_page_again() {
    let mut harness = listed(Vec::new());
    let commands = harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: said(90, 77, (3, "carl"), 3_000),
        },
    );
    assert_eq!(asked_page(&commands), Some(None));
}

/// A first page that failed is asked again at the next event of my
/// conversations, and at the next synchronization.
#[test]
fn a_failed_first_page_is_asked_again() {
    let mut harness = Harness::new();
    harness.connect(1, "Chez nous", Role::Member);
    let commands = harness.model.reply_arrived(
        SERVER,
        (Asked::Conversations, Err(RequestError::Interrupted)),
        &harness.states,
    );
    assert_eq!(asked_page(&commands), None);
    let commands = harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationClosed {
            channel_id: place(BOB_PLACE),
        }),
    );
    assert_eq!(asked_page(&commands), Some(None));
}
