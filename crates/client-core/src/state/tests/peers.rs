//! Messages in my direct message with each member (F373).

use disvoice_protocol::{
    Conversation, ConversationList, DirectEvent, DirectPeer, DirectPeers, HistoryState,
    PeerMessages, RequestId,
};

use super::*;
use crate::state::conversations::fixtures::{direct, group_of, participant, said};

fn peer(user: u64, messages: u64) -> DirectPeer {
    DirectPeer {
        user_id: id(user),
        messages: PeerMessages::new(messages).unwrap(),
    }
}

fn page(conversations: Vec<Conversation>) -> ServerMessage {
    ServerMessage::Direct(DirectEvent::Conversations {
        request_id: RequestId(1),
        conversations: ConversationList::new(conversations).unwrap(),
        state: HistoryState::Complete,
    })
}

/// F373: the counts of `welcome`, then those of my direct messages
/// created and deleted live; a group counts for nobody; a refreshed view
/// brings the server's again.
#[test]
fn peer_messages_follow_welcome_then_the_direct_messages() {
    let mut welcome = welcome();
    welcome.server.direct_peers = DirectPeers::new(vec![peer(2, 3), peer(3, 1)]).unwrap();
    let mut state = ServerState::from_welcome(&welcome);
    assert_eq!(state.peer_messages(id(2)), 3);
    assert_eq!(state.peer_messages(id(4)), 0);
    let me = participant(1, "moi");
    let bob = direct(40, (me.clone(), participant(2, "bob")), 2_000, (None, 0));
    let dave = direct(41, (me.clone(), participant(4, "dave")), 2_000, (None, 0));
    let group = group_of(
        42,
        vec![me, participant(2, "bob"), participant(3, "carl")],
        (id(1), None),
    );
    state.apply(&page(vec![bob, dave, group]));
    for (message, place, author) in [(70, 40, 1), (71, 40, 2), (72, 41, 4), (73, 42, 3)] {
        state.apply(&ServerMessage::MessageCreated {
            message: said(message, place, (author, "someone"), 3_000),
        });
    }
    assert_eq!(state.peer_messages(id(2)), 5);
    assert_eq!(state.peer_messages(id(4)), 1);
    assert_eq!(state.peer_messages(id(3)), 1, "a group does not count");
    state.apply(&ServerMessage::MessageDeleted {
        channel_id: id(41),
        message_id: id(72),
    });
    assert_eq!(state.peer_messages(id(4)), 0);
    state.apply(&ServerMessage::ViewRefreshed {
        server: welcome.server.clone(),
    });
    assert_eq!(state.peer_messages(id(2)), 3);
}

/// F373, as it stands: a `history_reset` of our direct message leaves
/// the count as it was; the next `welcome` or refreshed view gives the
/// server's again.
#[test]
fn a_history_reset_leaves_the_count_unchanged() {
    let mut welcome = welcome();
    welcome.server.direct_peers = DirectPeers::new(vec![peer(2, 3)]).unwrap();
    let mut state = ServerState::from_welcome(&welcome);
    let bob = direct(
        40,
        (participant(1, "moi"), participant(2, "bob")),
        2_000,
        (None, 0),
    );
    state.apply(&page(vec![bob]));
    state.apply(&ServerMessage::HistoryReset { channel_id: id(40) });
    assert_eq!(state.peer_messages(id(2)), 3);
}
