//! A group changed live, then a page or an answer read late (F318 to
//! F320): the live change stays.

use disvoice_protocol::{
    Conversation, ConversationChange, ConversationList, DirectEvent, HistoryState, RequestId,
    UserId,
};

use super::*;
use crate::state::conversations::fixtures::{group_of, participant, update_of};

const GROUP: u64 = 50;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn trio() -> Vec<disvoice_protocol::Participant> {
    vec![
        participant(1, "moi"),
        participant(2, "bob"),
        participant(3, "carl"),
    ]
}

fn page(conversation: Conversation) -> ServerMessage {
    ServerMessage::Direct(DirectEvent::Conversations {
        request_id: RequestId(1),
        conversations: ConversationList::new(vec![conversation]).unwrap(),
        state: HistoryState::Complete,
    })
}

/// Bob removed and the group named "Raid", as the event says.
fn bob_removed(stale: &Conversation) -> ServerMessage {
    let update = update_of(
        stale,
        vec![participant(1, "moi"), participant(3, "carl")],
        (user(1), Some("Raid")),
        ConversationChange::Removed { user_id: user(2) },
    );
    ServerMessage::Direct(DirectEvent::ConversationUpdated(update))
}

fn shape(state: &ServerState) -> (String, usize) {
    let known = state.conversations().get(id(GROUP)).expect("listed");
    (known.title(user(1)), known.participants().len())
}

/// Listed group: the update, then a page answered before it.
#[test]
fn a_late_page_keeps_a_live_update_of_a_listed_group() {
    let mut state = ServerState::from_welcome(&welcome());
    let stale = group_of(GROUP, trio(), (user(1), None));
    state.apply(&page(stale.clone()));
    state.apply(&bob_removed(&stale));
    assert_eq!(shape(&state), ("Raid".to_owned(), 2));
    state.apply(&page(stale));
    assert_eq!(shape(&state), ("Raid".to_owned(), 2));
}

/// Group not listed yet: the update waits, the late page enters with it.
#[test]
fn an_update_before_the_page_applies_when_it_enters() {
    let mut state = ServerState::from_welcome(&welcome());
    let stale = group_of(GROUP, trio(), (user(1), None));
    state.apply(&bob_removed(&stale));
    state.apply(&page(stale));
    assert_eq!(shape(&state), ("Raid".to_owned(), 2));
}
