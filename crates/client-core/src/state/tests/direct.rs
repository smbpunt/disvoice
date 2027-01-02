//! My direct messages in the server's state (F322 to F325).

use disvoice_protocol::{
    ChannelAction as Listed, ChannelId, Conversation, ConversationList, DirectEvent, HistoryState,
    MentionSet, MessageId, RequestId,
};

use super::*;
use crate::state::conversations::fixtures::{direct, group, participant, said};
use crate::state::places::PlaceInfo;
use crate::state::rights::fixtures::without;
use crate::state::rights::{ChannelAction, MessageGesture};

/// Conversation with "bob" (2), not in the layout.
const BOB_PLACE: u64 = 40;

fn with_bob() -> (
    disvoice_protocol::Participant,
    disvoice_protocol::Participant,
) {
    (participant(1, "moi"), participant(2, "bob"))
}

fn page(conversations: Vec<Conversation>) -> ServerMessage {
    ServerMessage::Direct(DirectEvent::Conversations {
        request_id: RequestId(1),
        conversations: ConversationList::new(conversations).unwrap(),
        state: HistoryState::Complete,
    })
}

fn opened(conversation: Conversation) -> ServerMessage {
    ServerMessage::Direct(DirectEvent::ConversationOpened { conversation })
}

fn place(value: u64) -> ChannelId {
    id(value)
}

/// F323: one function tells a channel, a listed conversation and an
/// unknown identifier apart.
#[test]
fn the_place_is_a_channel_a_conversation_or_nothing() {
    let mut state = ServerState::from_welcome(&welcome());
    state.apply(&page(vec![direct(BOB_PLACE, with_bob(), 2_000, (None, 0))]));
    assert!(matches!(state.place(place(1)), Some(PlaceInfo::Channel(info)) if info.id == place(1)));
    assert!(
        matches!(state.place(place(BOB_PLACE)), Some(PlaceInfo::Conversation(known)) if known.id() == place(BOB_PLACE))
    );
    assert!(state.place(place(99)).is_none());
    assert!(!state.has_place(place(99)));
}

/// F322, F324: the unread of an appearing conversation are the
/// server's, its last message included: the `message_created` that
/// follows `conversation_opened` is not counted twice; the next one is.
#[test]
fn an_opened_conversation_counts_its_first_message_once() {
    let mut state = ServerState::from_welcome(&welcome());
    let first = said(70, BOB_PLACE, (2, "bob"), 3_000);
    state.apply(&opened(direct(
        BOB_PLACE,
        with_bob(),
        3_000,
        (Some(first.clone()), 1),
    )));
    state.apply(&ServerMessage::MessageCreated { message: first });
    assert_eq!(state.unread(place(BOB_PLACE)), 1);
    state.apply(&ServerMessage::MessageCreated {
        message: said(71, BOB_PLACE, (2, "bob"), 4_000),
    });
    assert_eq!(state.unread(place(BOB_PLACE)), 2);
}

/// F324: `welcome` announces the unread of a conversation not listed
/// yet; its page brings the same count, not a second one.
#[test]
fn welcome_unread_of_a_conversation_are_not_doubled_by_its_page() {
    let mut welcome = welcome();
    welcome.server.unread.push(UnreadCount {
        channel_id: place(BOB_PLACE),
        count: 2,
        mentions: 0,
        everyone_mentions: 0,
        replies: 0,
    });
    let mut state = ServerState::from_welcome(&welcome);
    assert!(state.conversations().holds(place(BOB_PLACE)));
    let last = said(72, BOB_PLACE, (2, "bob"), 3_000);
    state.apply(&page(vec![direct(
        BOB_PLACE,
        with_bob(),
        3_000,
        (Some(last), 2),
    )]));
    assert_eq!(state.unread(place(BOB_PLACE)), 2);
    assert!(!state.conversations().awaits_announced());
}

/// F622: a page that holds nothing this version knows gives no bound to go on
/// from: it is not asked again without end.
#[test]
fn a_page_of_unknown_conversations_is_the_last_one() {
    let mut welcome = welcome();
    welcome.server.unread.push(UnreadCount {
        channel_id: place(BOB_PLACE),
        count: 2,
        mentions: 0,
        everyone_mentions: 0,
        replies: 0,
    });
    let answer = |conversations| {
        ServerMessage::Direct(DirectEvent::Conversations {
            request_id: RequestId(1),
            conversations: ConversationList::new(conversations).unwrap(),
            state: HistoryState::More,
        })
    };
    let mut state = ServerState::from_welcome(&welcome);
    state.apply(&answer(vec![direct(41, with_bob(), 2_000, (None, 0))]));
    assert!(state.conversations().awaits_announced());
    state.apply(&answer(Vec::new()));
    assert!(!state.conversations().awaits_announced());
}

/// F325: hidden, the conversation leaves the list with what was loaded;
/// it comes back, with its unread, at the next message.
#[test]
fn a_hidden_conversation_comes_back_at_the_next_message() {
    let mut state = ServerState::from_welcome(&welcome());
    state.apply(&page(vec![direct(BOB_PLACE, with_bob(), 2_000, (None, 0))]));
    state.apply(&ServerMessage::Direct(DirectEvent::ConversationClosed {
        channel_id: place(BOB_PLACE),
    }));
    assert!(!state.has_place(place(BOB_PLACE)));
    let next = said(73, BOB_PLACE, (2, "bob"), 5_000);
    state.apply(&opened(direct(
        BOB_PLACE,
        with_bob(),
        5_000,
        (Some(next.clone()), 1),
    )));
    state.apply(&ServerMessage::MessageCreated { message: next });
    assert!(state.has_place(place(BOB_PLACE)));
    assert_eq!(state.unread(place(BOB_PLACE)), 1);
}

/// F317, F323: a new layout keeps my conversations and their chat; files
/// are open to every participant whatever the channels say.
#[test]
fn a_layout_change_keeps_my_conversations() {
    let mut state = ServerState::from_welcome(&welcome());
    let last = said(74, BOB_PLACE, (2, "bob"), 3_000);
    state.apply(&page(vec![direct(
        BOB_PLACE,
        with_bob(),
        3_000,
        (Some(last), 1),
    )]));
    let mut closed = channel(1);
    closed.can = without(closed.can, &[Listed::SendFiles]);
    state.apply(&ServerMessage::LayoutChanged {
        categories: Vec::new(),
        channels: vec![closed],
    });
    assert_eq!(state.unread(place(BOB_PLACE)), 1);
    assert!(!state.may_in(place(1), ChannelAction::SendFiles));
    assert!(state.may_in(place(BOB_PLACE), ChannelAction::SendFiles));
}

/// F322: bob's first message, deleted, takes its unread along; the
/// conversation has nothing left to read.
#[test]
fn a_first_message_deleted_takes_its_unread_along() {
    let mut state = ServerState::from_welcome(&welcome());
    let first = said(75, BOB_PLACE, (2, "bob"), 3_000);
    state.apply(&opened(direct(
        BOB_PLACE,
        with_bob(),
        3_000,
        (Some(first.clone()), 1),
    )));
    state.apply(&ServerMessage::MessageCreated { message: first });
    state.apply(&ServerMessage::MessageDeleted {
        channel_id: place(BOB_PLACE),
        message_id: MessageId::new(75).unwrap(),
    });
    assert_eq!(state.unread(place(BOB_PLACE)), 0);
}

/// The answer to `open_direct`, read after bob's first message that the
/// server sent after it, neither erases its unread nor its excerpt.
#[test]
fn an_answer_read_after_a_live_message_keeps_it() {
    let mut state = ServerState::from_welcome(&welcome());
    let first = said(76, BOB_PLACE, (2, "bob"), 3_000);
    state.apply(&ServerMessage::MessageCreated {
        message: first.clone(),
    });
    state.apply(&ServerMessage::Direct(DirectEvent::Conversation {
        request_id: RequestId(2),
        conversation: direct(BOB_PLACE, with_bob(), 1_000, (None, 0)),
    }));
    assert_eq!(state.unread(place(BOB_PLACE)), 1);
    let listed = state.conversations().get(place(BOB_PLACE)).unwrap();
    assert_eq!(listed.last_message().map(|last| last.id), Some(first.id));
}

/// A page answered before the conversation was hidden, read after the
/// hiding, brings no ghost back.
#[test]
fn a_late_page_brings_no_hidden_conversation_back() {
    let mut state = ServerState::from_welcome(&welcome());
    let bob = direct(BOB_PLACE, with_bob(), 2_000, (None, 0));
    state.apply(&page(vec![bob.clone()]));
    state.apply(&ServerMessage::Direct(DirectEvent::ConversationClosed {
        channel_id: place(BOB_PLACE),
    }));
    state.apply(&page(vec![bob]));
    assert!(!state.has_place(place(BOB_PLACE)));
}

/// F324: the whole server's unread count the groups, as the list does.
#[test]
fn the_total_counts_the_groups() {
    let mut state = ServerState::from_welcome(&welcome());
    let before = state.total_unread();
    let group_place = 50;
    state.apply(&page(vec![group(group_place, participant(1, "moi"))]));
    state.apply(&ServerMessage::MessageCreated {
        message: said(77, group_place, (2, "bob"), 3_000),
    });
    assert_eq!(state.unread(place(group_place)), 1);
    assert_eq!(state.total_unread(), before + 1);
}

/// F33, F34, F217, F316, F326: in a channel an admin pins and moderates,
/// a member does neither; in a conversation every participant pins and
/// nobody moderates, an admin included.
#[test]
fn pinning_and_moderating_follow_the_place() {
    let (channel, conversation) = (place(1), place(BOB_PLACE));
    for role in [Role::Admin, Role::Member] {
        let mut state = ServerState::from_welcome(&welcome());
        state.apply(&page(vec![direct(BOB_PLACE, with_bob(), 2_000, (None, 0))]));
        state.apply(&crate::state::role::fixtures::my_role(role));
        let pins = |place| state.may_in(place, ChannelAction::Pin);
        let moderates = |place: ChannelId| {
            let theirs = said(78, place.get(), (2, "bob"), 3_000);
            let deletes = state.may_on_message(&theirs, MessageGesture::Delete);
            assert_eq!(state.may_in(place, ChannelAction::ClearReaction), deletes);
            deletes
        };
        let admin = role == Role::Admin;
        assert_eq!((pins(channel), moderates(channel)), (admin, admin));
        assert_eq!((pins(conversation), moderates(conversation)), (true, false));
    }
}

/// F316: `@all` exists only in channels; received in a conversation it is
/// neither counted nor kept on the message, live or in a page.
#[test]
fn everyone_is_refused_in_a_conversation() {
    let mut state = ServerState::from_welcome(&welcome());
    state.apply(&page(vec![direct(BOB_PLACE, with_bob(), 2_000, (None, 0))]));
    let mut live = said(78, BOB_PLACE, (2, "bob"), 3_000);
    live.mentions = MentionSet::Everyone;
    state.apply(&ServerMessage::MessageCreated { message: live });
    assert_eq!(state.unread(place(BOB_PLACE)), 1);
    assert_eq!(state.unread_mentions(place(BOB_PLACE)), 0);
    let kept = state.messages(place(BOB_PLACE));
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].mentions, MentionSet::none());
}

/// F323, F324: a refreshed view keeps my conversations, their unread
/// those of the snapshot; a conversation the snapshot announces and the
/// list lacks waits for its page.
#[test]
fn a_refreshed_view_keeps_my_conversations() {
    let mut state = ServerState::from_welcome(&welcome());
    let last = said(79, BOB_PLACE, (2, "bob"), 3_000);
    state.apply(&page(vec![direct(
        BOB_PLACE,
        with_bob(),
        3_000,
        (Some(last), 1),
    )]));
    let unread = |place_id, count| UnreadCount {
        channel_id: place(place_id),
        count,
        mentions: 0,
        everyone_mentions: 0,
        replies: 0,
    };
    let mut server = welcome().server;
    server.unread = vec![unread(BOB_PLACE, 3), unread(41, 2)];
    state.apply(&ServerMessage::ViewRefreshed { server });
    assert!(state.has_place(place(BOB_PLACE)));
    assert_eq!(state.unread(place(BOB_PLACE)), 3);
    assert!(state.conversations().holds(place(41)));
    assert!(!state.has_place(place(41)), "waits for its page");
}

/// F323: the last message deleted, the excerpt becomes the message before
/// it when the latest messages are loaded; otherwise the old excerpt
/// stays until the next page, never an empty one.
#[test]
fn a_deleted_last_message_never_leaves_an_empty_excerpt() {
    let mut state = ServerState::from_welcome(&welcome());
    let old = said(80, BOB_PLACE, (2, "bob"), 2_000);
    state.apply(&page(vec![direct(
        BOB_PLACE,
        with_bob(),
        2_000,
        (Some(old), 0),
    )]));
    state.apply(&ServerMessage::MessageDeleted {
        channel_id: place(BOB_PLACE),
        message_id: MessageId::new(80).unwrap(),
    });
    assert_eq!(state_last(&state), Some(80), "unknown before: kept");
    state.apply(&ServerMessage::MessageCreated {
        message: said(81, BOB_PLACE, (2, "bob"), 3_000),
    });
    state.apply(&ServerMessage::MessageCreated {
        message: said(82, BOB_PLACE, (2, "bob"), 4_000),
    });
    state.apply(&ServerMessage::MessageDeleted {
        channel_id: place(BOB_PLACE),
        message_id: MessageId::new(82).unwrap(),
    });
    assert_eq!(state_last(&state), Some(81));
}

fn state_last(state: &ServerState) -> Option<u64> {
    let listed = state.conversations().get(place(BOB_PLACE))?;
    listed.last_message().map(|last| last.id.get())
}
