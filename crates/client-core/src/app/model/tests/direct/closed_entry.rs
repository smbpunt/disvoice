//! A direct message whose composer is replaced (F332, F336, F339), for
//! each state: blocked by me, read-only, refused, two at once. Nothing
//! adds to it, from the menu or otherwise; what removes stays.

use disvoice_protocol::{
    Conversation, ConversationState, History, HistoryState, MessageId, PinState, PinnedMessages,
    ServerMessage, UserId,
};

use super::super::{BOB, Harness, ME};
use super::blocking::answered;
use super::{BOB_PLACE, SERVER, listed, open, place, said, with_bob};
use crate::app::intent::{Intent, PinIntent, ReactIntent, ReplyIntent};
use crate::app::view::MessageAction::{self, CopyText, Delete, Unpin};
use crate::state::{DirectChoice, Entry};

fn bob_in(state: ConversationState) -> Conversation {
    let mut parts = with_bob(2_000, false).into_parts();
    parts.state = state;
    Conversation::new(parts).unwrap()
}

/// Our direct message in `state`, bob blocked if `blocked`, shown with
/// a message of bob (pinned), and one of mine.
fn shown(state: ConversationState, blocked: bool) -> Harness {
    let mut harness = listed(vec![bob_in(state)]);
    if blocked {
        answered(
            &mut harness,
            DirectChoice::Block(UserId::new(BOB).unwrap()),
            Ok(()),
        );
    }
    open(&mut harness, BOB_PLACE);
    let mut his = said(70, BOB_PLACE, (BOB, "bob"), 3_000);
    his.pin = PinState::Pinned;
    let mine = said(71, BOB_PLACE, (ME, "alice"), 3_001);
    harness.message(
        SERVER,
        ServerMessage::History(History {
            channel_id: place(BOB_PLACE),
            messages: vec![his, mine],
            older: HistoryState::Complete,
            newer: HistoryState::Complete,
            reactions: Vec::new(),
            pins: PinnedMessages::default(),
        }),
    );
    harness
}

/// The actions of the menu of message `index`, opened.
fn menu(harness: &mut Harness, id: u64) -> Vec<MessageAction> {
    let message = MessageId::new(id).unwrap();
    harness.intent(Intent::MessageMenu(
        crate::app::intent::MessageMenuIntent::Open(message),
    ));
    let chat = harness.server_view().chat().cloned().expect("shown");
    let shown = chat.messages.iter().find(|m| m.id == message).unwrap();
    let actions = shown.menu.clone().expect("menu open");
    harness.intent(Intent::MessageMenu(
        crate::app::intent::MessageMenuIntent::Close,
    ));
    actions.iter().map(|action| action.action).collect()
}

/// F332, F336, F339: blocked, read-only, refused, or two at once (read
/// only first, then my block):
/// the menu keeps unpin, copy and deleting mine; reacting, replying,
/// editing and pinning send nothing.
#[test]
fn nothing_adds_to_a_replaced_composer() {
    let bob = UserId::new(BOB).unwrap();
    for (state, blocked, entry) in [
        (ConversationState::Open, true, Entry::Blocked(bob)),
        (ConversationState::ReadOnly, false, Entry::ReadOnly(bob)),
        (ConversationState::ReadOnly, true, Entry::ReadOnly(bob)),
        (ConversationState::Refused, false, Entry::Refused(bob)),
        (ConversationState::Refused, true, Entry::Blocked(bob)),
    ] {
        let mut harness = shown(state, blocked);
        let server = harness.states.servers.get(&SERVER).unwrap();
        assert_eq!(server.entry(place(BOB_PLACE)), entry);
        let closed = harness.server_view().chat().unwrap().closed.clone();
        let closed = closed.expect("replaced");
        assert_eq!(closed.unblock.is_some(), entry == Entry::Blocked(bob));
        assert_eq!(menu(&mut harness, 70), [Unpin, CopyText]);
        assert_eq!(menu(&mut harness, 71), [CopyText, Delete]);
        let (his, mine) = (MessageId::new(70).unwrap(), MessageId::new(71).unwrap());
        for intent in [
            Intent::StartEdit(mine),
            Intent::Reply(ReplyIntent::Start(his)),
            Intent::React(ReactIntent::OpenForMessage(his)),
            Intent::Pins(PinIntent::Pin(mine)),
        ] {
            assert!(harness.intent(intent.clone()).is_empty(), "{intent:?}");
        }
        let chat = harness.server_view().chat().cloned().unwrap();
        assert!(chat.composer.reply.is_none() && !chat.composer.editing);
        assert!(chat.picker.is_none());
    }
}
