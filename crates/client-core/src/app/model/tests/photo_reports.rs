//! The rows the thread drew (F300): a report of the screen, not a gesture
//! of the user. It closes no menu, passes every panel, belongs to its
//! channel, and puts a visible author before the column.

use disvoice_protocol::{History, HistoryState, ServerMessage, Status};

use super::member_card::open_card;
use super::photo_budget::{FIRST, LAST, arrive_all, crowded, crowding, heavy, rows};
use super::photos::{SERVER, arrive, avatar, fetches, key};
use super::pins::page;
use super::{ANNONCES, DISCUSSION, channel, message, message_id};
use crate::app::intent::{Intent, MessageMenuIntent, ProfileIntent};

/// The rows of "annonces" drawn while a message menu, then the server
/// menu, is open: it stays open, the author of the rows still comes.
#[test]
fn rows_drawn_close_no_menu() {
    let (mut harness, _) = crowded();
    harness.intent(Intent::MessageMenu(MessageMenuIntent::Open(message_id(60))));
    let asked = fetches(&harness.intent(rows(&[1, 2, 3])));
    assert_eq!(asked, [format!("a{LAST}")]);
    let place = (SERVER, channel(ANNONCES));
    assert!(harness.model.message_menu.is_open_on(place, message_id(60)));
    harness.intent(Intent::ToggleServerMenu);
    assert!(harness.model.server_menu.is_some());
    harness.intent(rows(&[4, 5]));
    assert!(harness.model.server_menu.is_some());
}

/// A card open over the thread: the rows drawn still reach the model.
#[test]
fn rows_drawn_pass_an_open_card() {
    let (mut harness, _) = crowded();
    assert!(fetches(&harness.intent(open_card(FIRST))).is_empty());
    let asked = fetches(&harness.intent(rows(&[1, 2, 3])));
    assert_eq!(asked, [format!("a{LAST}")]);
    assert!(harness.model.card().is_some());
}

/// The rows of "annonces" reported once "discussion" is displayed (60
/// messages there too, the oldest from "m109"): they are not those of
/// "discussion", whose opening rows stay what is wanted.
#[test]
fn rows_of_another_channel_are_ignored() {
    let (mut harness, _) = crowded();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let mut history = page(DISCUSSION, (101, 160), HistoryState::Complete);
    if let ServerMessage::History(History { messages, .. }) = &mut history {
        let oldest = messages
            .iter_mut()
            .find(|m| m.id == message_id(101))
            .unwrap();
        *oldest = message(101, DISCUSSION, LAST);
        oldest.author_avatar = Some(avatar(&format!("a{LAST}")));
    }
    assert!(fetches(&harness.message(SERVER, history)).is_empty());
    let late = rows(&[101, 102, 103]);
    assert!(fetches(&harness.intent(late)).is_empty());
}

/// The download order is the order wanted: two in flight, then a row
/// drawn makes its author the next one, before the column's.
#[test]
fn a_visible_author_is_fetched_next() {
    let (mut harness, asked) = crowding();
    assert_eq!(asked, [format!("a{FIRST}"), format!("a{}", FIRST + 1)]);
    assert!(
        fetches(&harness.intent(rows(&[1, 2, 3]))).is_empty(),
        "no place"
    );
    let next = fetches(&arrive(&mut harness, &asked[0], heavy()));
    assert_eq!(next, [format!("a{LAST}")]);
    let next = fetches(&arrive(&mut harness, &asked[1], heavy()));
    assert_eq!(next, [format!("a{}", FIRST + 2)]);
}

/// Invisible to the others, I still see my own picture and theirs;
/// nothing is asked again.
#[test]
fn invisible_i_still_see_the_pictures() {
    let (mut harness, _) = crowded();
    let commands = harness.intent(Intent::Profile(ProfileIntent::ChooseStatus(
        Status::Invisible,
    )));
    assert!(fetches(&commands).is_empty());
    let members = harness.server_view().members.members;
    let first = members.iter().find(|m| m.user == super::user(FIRST));
    assert_eq!(
        first.and_then(|m| m.photo.clone()),
        Some(key(&format!("a{FIRST}")))
    );
    assert!(arrive_all(&mut harness, Vec::new()).is_empty());
    assert!(fetches(&harness.model.settle_photos(&harness.states)).is_empty());
}
