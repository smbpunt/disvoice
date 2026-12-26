//! The messages of the last screen given again when the wake-up cannot
//! change them, drawn again otherwise. Whether those given again are right
//! is checked by the harness at each step of every test.

use std::sync::Arc;

use disvoice_protocol::{Role, ServerMessage, SpeakingState};

use super::photo_budget::{LAST, arrive_all, crowded, rows};
use super::photos::{fetches, key};
use super::pins::{SERVER, opened};
use super::replies::created;
use super::{ANNONCES, BOB, Harness, channel, message, message_id, user};
use crate::app::intent::{Field, FilesIntent, Intent, MessageMenuIntent, PictureIntent};
use crate::app::model::bodies::drawn::Messages;
use crate::app::model::bodies::wakes::{after_event, after_intent};
use crate::app::view::{AppView, MainView, MessageView};
use crate::servers::{ServerEvent, ServerEventKind};

fn messages(view: &AppView) -> Arc<[MessageView]> {
    match &view.main {
        MainView::Server(server) => server.chat().map(|chat| Arc::clone(&chat.messages)),
        _ => None,
    }
    .expect("a thread")
}

/// The messages of the next published screen.
fn publish(harness: &mut Harness) -> Arc<[MessageView]> {
    messages(&harness.model.next_view(&harness.states))
}

/// One wake-up by an action, as the engine does it, nothing published.
fn act(harness: &mut Harness, intent: Intent) {
    let kept = after_intent(&intent);
    let commands = harness.model.handle_intent(intent, &harness.states);
    harness.model.woken(kept, &commands);
}

/// One wake-up by a server message, as the engine does it.
fn receive(harness: &mut Harness, message: ServerMessage) {
    let state = harness.states.servers.get_mut(&SERVER).expect("server");
    state.apply(&message);
    let kind = ServerEventKind::Message(Box::new(message));
    let kept = after_event(&kind);
    let event = ServerEvent {
        server: SERVER,
        kind,
    };
    let commands = harness.model.handle_event(&event, &harness.states);
    harness.model.woken(kept, &commands);
}

fn speaking() -> ServerMessage {
    ServerMessage::SpeakingChanged {
        user_id: user(BOB),
        channel_id: channel(super::SALON),
        state: SpeakingState::Speaking,
    }
}

fn posted(id: u64) -> ServerMessage {
    ServerMessage::MessageCreated {
        message: message(id, ANNONCES, BOB),
    }
}

/// A member speaks, I type, the cursor moves, the thread draws its rows:
/// the same slice is published, not an equal one.
#[test]
fn what_cannot_change_the_messages_publishes_the_same_ones() {
    let mut harness = opened(Role::Member);
    created(&mut harness, message(201, ANNONCES, BOB));
    let first = publish(&mut harness);
    receive(&mut harness, speaking());
    assert!(Arc::ptr_eq(&first, &publish(&mut harness)));
    for intent in [
        Intent::Edit(Field::Composer, "salut".into()),
        Intent::Caret(Field::Composer, 2),
        rows(&[201]),
    ] {
        act(&mut harness, intent.clone());
        assert!(Arc::ptr_eq(&first, &publish(&mut harness)), "{intent:?}");
    }
}

/// Two wake-ups before one screen: one that may change the messages has
/// them drawn again, whatever the other and their order.
#[test]
fn one_wake_up_that_may_change_the_messages_is_enough() {
    for speaking_last in [true, false] {
        let mut harness = opened(Role::Member);
        created(&mut harness, message(201, ANNONCES, BOB));
        let before = publish(&mut harness).len();
        let mut both = [posted(202), speaking()];
        if !speaking_last {
            both.reverse();
        }
        for message in both {
            receive(&mut harness, message);
        }
        assert_eq!(publish(&mut harness).len(), before + 1);
    }
}

/// F226: typing closes the menu open on a message: its message is drawn
/// again, without it.
#[test]
fn typing_that_closes_a_menu_draws_its_message_again() {
    for intent in [
        Intent::Edit(Field::Composer, "a".into()),
        Intent::Caret(Field::Composer, 0),
    ] {
        let mut harness = opened(Role::Member);
        created(&mut harness, message(201, ANNONCES, BOB));
        act(
            &mut harness,
            Intent::MessageMenu(MessageMenuIntent::Open(message_id(201))),
        );
        assert!(publish(&mut harness).iter().any(MessageView::menu_open));
        act(&mut harness, intent);
        assert!(!publish(&mut harness).iter().any(MessageView::menu_open));
    }
}

/// F300: a picture that leaves the memory draws the messages again,
/// whatever the wake-up: its author is in initials.
#[test]
fn a_picture_gone_from_memory_draws_the_messages_again() {
    let (mut harness, _) = crowded();
    let asked = fetches(&harness.intent(rows(&[1])));
    arrive_all(&mut harness, asked);
    let photo = |harness: &mut Harness| {
        let messages = publish(harness);
        let oldest = messages.iter().find(|shown| shown.id == message_id(1));
        oldest.expect("message 1").author_photo.clone()
    };
    assert_eq!(photo(&mut harness), Some(key(&format!("a{LAST}"))));
    let photos = &mut harness.model.files.photos;
    assert!(photos.changed((SERVER, user(LAST)), None).is_empty());
    harness.model.woken(Messages::Kept, &[]);
    assert_eq!(photo(&mut harness), None);
}

/// The rest draws the messages again: another field, a picture near the
/// visible zone (its GIF starts), a message received.
#[test]
fn everything_else_draws_the_messages_again() {
    for intent in [
        Intent::Edit(Field::EmojiSearch, "a".into()),
        Intent::Caret(Field::Search, 1),
        Intent::Files(FilesIntent::Pictures(PictureIntent::Near(Vec::new()))),
        Intent::Cancel,
        Intent::SendDraft,
    ] {
        assert_eq!(after_intent(&intent), Messages::Redrawn, "{intent:?}");
    }
    let event = ServerEventKind::Message(Box::new(posted(1)));
    assert_eq!(after_event(&event), Messages::Redrawn);
    assert_eq!(
        after_event(&ServerEventKind::Synchronized),
        Messages::Redrawn
    );
}
