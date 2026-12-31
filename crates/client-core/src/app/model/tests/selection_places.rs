//! The selection goes away with the thread it is in (F560): another channel,
//! a direct message, another server, a page without a thread; and it does
//! not come back with it. Each place holds a message of the same number and
//! the same text, so that only the place tells them apart.

use crate::state::Role;
use disvoice_protocol::{ChatMessage, MessageBody, MessageContent, ServerMessage};

use super::direct::{BOB_PLACE, listed_as, with_bob};
use super::pins::SERVER;
use super::{ANNONCES, BOB, DISCUSSION, Harness, SALON, channel, message, message_id};
use crate::app::intent::Intent;
use crate::app::selection::{Pointed, Press, PressedOn, ShownThread, ThreadSelection};
use crate::servers::ServerId;

const OTHER: ServerId = ServerId(2);
const TEXT: &str = "le même texte";

fn receive(harness: &mut Harness, server: ServerId, place: u64) {
    let message = ChatMessage {
        content: MessageContent::text(MessageBody::new(TEXT).unwrap()),
        ..message(1, place, BOB)
    };
    harness.message(server, ServerMessage::MessageCreated { message });
}

/// Two servers and a conversation, "annonces" of the first one shown.
fn places() -> Harness {
    let mut harness = listed_as(Role::Admin, vec![with_bob(2_000, false)]);
    harness.connect_in_background(2, "Deux", Role::Admin);
    for place in [ANNONCES, DISCUSSION, SALON, BOB_PLACE] {
        receive(&mut harness, SERVER, place);
    }
    receive(&mut harness, OTHER, ANNONCES);
    harness.intent(Intent::SelectServer(OTHER));
    go(&mut harness, ANNONCES);
    harness.intent(Intent::SelectServer(SERVER));
    go(&mut harness, ANNONCES);
    harness
}

fn go(harness: &mut Harness, place: u64) {
    harness.intent(Intent::SelectChannel(channel(place)));
}

fn shown(harness: &Harness) -> Option<ShownThread> {
    ShownThread::of(&harness.view())
}

/// The first two letters of the message, dragged over; `held`: the button
/// still down.
fn selected(thread: &ShownThread, held: bool) -> ThreadSelection {
    let at = |offset| Pointed {
        message: message_id(1),
        edge: offset,
        character: offset,
    };
    let mut selection = ThreadSelection::default();
    let press = Press {
        at: (0.0, 0.0),
        nearest: at(0),
        on: PressedOn::Text,
        clicks: 1,
    };
    selection.press(press, thread.messages());
    selection.drag((50.0, 0.0), at(2), true, thread.messages());
    if !held {
        selection.release();
    }
    assert_eq!(selection.copied(thread.messages()).as_deref(), Some("le"));
    selection
}

/// Selects in "annonces", leaves with `leave`, comes back: gone at once and
/// for good, the gesture with it.
fn goes_with(leave: impl Fn(&mut Harness), has_thread: bool) {
    for held in [false, true] {
        let mut harness = places();
        let home = shown(&harness).unwrap();
        assert_eq!((home.server, home.channel), (SERVER, channel(ANNONCES)));
        let mut selection = selected(&home, held);

        leave(&mut harness);
        let away = shown(&harness);
        assert_eq!(away.is_some(), has_thread);
        if let Some(away) = &away {
            assert_ne!(
                (away.server, away.channel),
                (home.server, home.channel),
                "another place"
            );
            assert_eq!(away.messages[0].id, home.messages[0].id);
            assert_eq!(away.messages[0].text, home.messages[0].text);
        }
        assert!(selection.follow(Some(&home), away.as_ref()));
        assert!(!selection.is_held());
        assert_eq!(selection.range_in(message_id(1)), None);

        harness.intent(Intent::SelectServer(SERVER));
        go(&mut harness, ANNONCES);
        let back = shown(&harness).unwrap();
        assert_eq!(back, home, "the same thread again");
        assert!(!selection.follow(away.as_ref(), Some(&back)));
        assert_eq!(selection.copied(&back.messages), None);
    }
}

/// F560: another channel removes the selection.
#[test]
fn the_selection_goes_away_with_its_channel() {
    goes_with(|harness| go(harness, DISCUSSION), true);
}

/// F560, F316: a direct message does too.
#[test]
fn the_selection_goes_away_with_a_direct_message() {
    goes_with(|harness| go(harness, BOB_PLACE), true);
}

/// F560: so does another server, even on the channel of the same number.
#[test]
fn the_selection_goes_away_with_its_server() {
    goes_with(
        |harness| {
            harness.intent(Intent::SelectServer(OTHER));
        },
        true,
    );
}

/// F560: and a page without a thread, as the home.
#[test]
fn the_selection_goes_away_on_a_page_without_a_thread() {
    goes_with(
        |harness| {
            harness.intent(Intent::OpenHome);
        },
        false,
    );
}

/// F560: the same place, published again, keeps it.
#[test]
fn the_selection_stays_while_its_thread_is_shown() {
    let mut harness = places();
    let before = shown(&harness).unwrap();
    let mut selection = selected(&before, false);
    receive(&mut harness, OTHER, DISCUSSION);
    let after = shown(&harness).unwrap();
    assert!(!selection.follow(Some(&before), Some(&after)));
    assert_eq!(selection.copied(&after.messages).as_deref(), Some("le"));
}
