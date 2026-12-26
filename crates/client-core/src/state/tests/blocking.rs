//! Blocking, refusal and features in the server's state (F332, F335 to
//! F340): the composer of a place, a blocked member's messages, what the
//! server disables live.

use disvoice_protocol::{
    BlockedIds, ChannelId, Conversation, ConversationKind, ConversationList, ConversationState,
    DirectEvent, DirectPolicy, FeatureState, HistoryState, RequestId, ServerFeatures, UserId,
};

use super::*;
use crate::state::controls::{DirectChoice, Entry};
use crate::state::conversations::fixtures::{direct, group_of, participant, said};

/// Conversation with "bob" (2).
const BOB_PLACE: u64 = 40;
/// Group of me, bob and carl (3).
const GROUP: u64 = 50;

fn bob() -> UserId {
    id(2)
}

fn place(value: u64) -> ChannelId {
    id(value)
}

fn with_bob(state: ConversationState) -> Conversation {
    let open = direct(
        BOB_PLACE,
        (participant(1, "moi"), participant(2, "bob")),
        2_000,
        (None, 0),
    );
    let mut parts = open.into_parts();
    parts.state = state;
    Conversation::new(parts).unwrap()
}

fn our_group() -> Conversation {
    let participants = vec![
        participant(1, "moi"),
        participant(2, "bob"),
        participant(3, "carl"),
    ];
    group_of(GROUP, participants, (id(1), None))
}

fn page(conversations: Vec<Conversation>) -> ServerMessage {
    ServerMessage::Direct(DirectEvent::Conversations {
        request_id: RequestId(1),
        conversations: ConversationList::new(conversations).unwrap(),
        state: HistoryState::Complete,
    })
}

/// My state with our direct message (in `state`) and our group listed.
fn listed(state: ConversationState) -> ServerState {
    let mut server = ServerState::from_welcome(&welcome());
    server.apply(&page(vec![with_bob(state), our_group()]));
    server
}

fn features(direct_messages: FeatureState, groups: FeatureState) -> ServerMessage {
    ServerMessage::Direct(DirectEvent::ServerFeaturesChanged {
        features: ServerFeatures {
            playback: FeatureState::Enabled,
            music: FeatureState::Disabled,
            direct_messages,
            groups,
            server_photo: FeatureState::Enabled,
            link_previews: FeatureState::Disabled,
        },
    })
}

/// F332, F336: the composer of our direct message is open, replaced
/// once I block bob (only on the server's `ack`), open again once I
/// unblock him; bob banned, the server's read-only state wins over my
/// block. A group stays open whoever is blocked in it.
#[test]
fn the_composer_follows_my_block_and_the_server_state() {
    let mut state = listed(ConversationState::Open);
    assert_eq!(state.entry(place(BOB_PLACE)), Entry::Open);
    state.chosen(DirectChoice::Block(bob()));
    assert!(state.blocks(bob()));
    assert_eq!(state.entry(place(BOB_PLACE)), Entry::Blocked(bob()));
    assert_eq!(state.entry(place(GROUP)), Entry::Open);
    assert_eq!(state.entry(place(1)), Entry::Open, "a channel");
    state.chosen(DirectChoice::Unblock(bob()));
    assert_eq!(state.entry(place(BOB_PLACE)), Entry::Open);

    let mut banned = listed(ConversationState::ReadOnly);
    assert_eq!(banned.entry(place(BOB_PLACE)), Entry::ReadOnly(bob()));
    banned.chosen(DirectChoice::Block(bob()));
    assert_eq!(banned.entry(place(BOB_PLACE)), Entry::ReadOnly(bob()));
}

/// F335, F339: `welcome` gives my blocked members and my refusal; a
/// reconnection reads them back, an acknowledged refusal is kept.
#[test]
fn welcome_gives_my_blocks_and_my_refusal() {
    let mut first = welcome();
    first.blocked = BlockedIds::new(vec![bob()]).unwrap();
    first.direct_policy = DirectPolicy::Nobody;
    let mut state = ServerState::from_welcome(&first);
    assert!(state.blocks(bob()));
    assert!(!state.blocks(id(3)));
    assert_eq!(state.direct_policy(), DirectPolicy::Nobody);
    state.chosen(DirectChoice::Policy(DirectPolicy::Everyone));
    assert_eq!(state.direct_policy(), DirectPolicy::Everyone);
    // The server's word after a reconnection.
    let again = ServerState::from_welcome(&first);
    assert_eq!(again.direct_policy(), DirectPolicy::Nobody);
}

/// F335, F339: a refreshed view keeps my blocks and my refusal, which
/// its snapshot does not hold.
#[test]
fn a_refreshed_view_keeps_my_controls() {
    let mut state = listed(ConversationState::Open);
    state.chosen(DirectChoice::Block(bob()));
    state.chosen(DirectChoice::Policy(DirectPolicy::Nobody));
    state.apply(&ServerMessage::ViewRefreshed {
        server: welcome().server,
    });
    assert!(state.blocks(bob()));
    assert_eq!(state.direct_policy(), DirectPolicy::Nobody);
    assert_eq!(state.entry(place(BOB_PLACE)), Entry::Blocked(bob()));
}

/// F337, F338: a message of a member I blocked, received in a group, is
/// shown but counts no unread; in a channel it counts as before; once
/// unblocked, his messages count again.
#[test]
fn a_blocked_member_counts_no_unread_in_a_group() {
    let mut state = listed(ConversationState::Open);
    state.chosen(DirectChoice::Block(bob()));
    let created = |message| ServerMessage::MessageCreated { message };
    state.apply(&created(said(90, GROUP, (2, "bob"), 3_000)));
    assert_eq!(state.unread(place(GROUP)), 0);
    assert_eq!(state.messages(place(GROUP)).len(), 1, "shown all the same");
    state.apply(&created(said(91, GROUP, (3, "carl"), 3_001)));
    assert_eq!(state.unread(place(GROUP)), 1);
    state.apply(&created(said(92, 1, (2, "bob"), 3_002)));
    assert_eq!(state.unread(place(1)), 1, "a channel is unchanged");
    state.chosen(DirectChoice::Unblock(bob()));
    state.apply(&created(said(93, GROUP, (2, "bob"), 3_003)));
    assert_eq!(state.unread(place(GROUP)), 2);
}

/// F340: groups disabled live, the groups leave with their messages and
/// unread, our direct message stays, the pages start over; a page older
/// than the change does not bring a group back. Direct messages
/// disabled, every conversation leaves.
#[test]
fn disabled_features_take_the_conversations_away() {
    let mut state = listed(ConversationState::Open);
    state.apply(&ServerMessage::MessageCreated {
        message: said(90, GROUP, (3, "carl"), 3_000),
    });
    state.apply(&features(FeatureState::Enabled, FeatureState::Disabled));
    assert!(!state.serves(ConversationKind::Group));
    assert!(state.serves(ConversationKind::Direct));
    assert!(state.place(place(GROUP)).is_none());
    assert_eq!(state.unread(place(GROUP)), 0);
    assert!(state.place(place(BOB_PLACE)).is_some());
    assert_eq!(state.conversations().pages(), None, "asked again");
    state.apply(&page(vec![with_bob(ConversationState::Open), our_group()]));
    assert!(state.place(place(GROUP)).is_none(), "a late page");
    assert!(state.place(place(BOB_PLACE)).is_some());

    state.apply(&features(FeatureState::Disabled, FeatureState::Enabled));
    assert!(!state.serves(ConversationKind::Direct));
    assert!(
        !state.serves(ConversationKind::Group),
        "inside direct messages"
    );
    assert!(state.conversations().list().is_empty());
    assert!(state.place(place(BOB_PLACE)).is_none());
}

/// F332: bob banned during my session, our direct message turns
/// read-only live; the ban ends without any event, and the answer to my
/// `open_direct` that says "open" is the truth: the composer comes back.
/// A page that says "open" after the update is taken too.
#[test]
fn an_answer_after_a_ban_reopens_the_composer() {
    let mut state = listed(ConversationState::Open);
    let read_only = |state: &mut ServerState| {
        let mut parts = with_bob(ConversationState::Open).into_parts();
        let update = disvoice_protocol::ConversationUpdate::new(
            disvoice_protocol::ConversationUpdateParts {
                channel_id: parts.channel_id,
                name: parts.name.take(),
                manager: parts.manager,
                participants: parts.participants,
                state: ConversationState::ReadOnly,
                change: disvoice_protocol::ConversationChange::StateChanged,
            },
        )
        .unwrap();
        state.apply(&ServerMessage::Direct(DirectEvent::ConversationUpdated(
            update,
        )));
        assert_eq!(state.entry(place(BOB_PLACE)), Entry::ReadOnly(bob()));
    };
    read_only(&mut state);
    state.apply(&ServerMessage::Direct(DirectEvent::Conversation {
        request_id: RequestId(3),
        conversation: with_bob(ConversationState::Open),
    }));
    assert_eq!(state.entry(place(BOB_PLACE)), Entry::Open);

    read_only(&mut state);
    state.apply(&page(vec![with_bob(ConversationState::Open)]));
    assert_eq!(state.entry(place(BOB_PLACE)), Entry::Open);
}

/// F340: a refreshed view whose snapshot disables groups takes them
/// away, as the live event does; our direct message stays.
#[test]
fn a_refreshed_view_applies_its_features() {
    let mut state = listed(ConversationState::Open);
    let mut server = welcome().server;
    server.features.groups = FeatureState::Disabled;
    state.apply(&ServerMessage::ViewRefreshed { server });
    assert!(!state.serves(ConversationKind::Group));
    assert!(state.place(place(GROUP)).is_none());
    assert!(state.place(place(BOB_PLACE)).is_some());
}
