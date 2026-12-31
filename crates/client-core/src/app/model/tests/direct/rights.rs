//! Rights on the messages of a conversation (F316, F326): every
//! participant pins, nobody deletes another's message or removes
//! another's reaction, an admin included.

use crate::state::Role;
use disvoice_protocol::{
    History, HistoryState, MessageReaction, OwnReaction, PinnedMessages, ReactionCount,
    ServerMessage,
};

use super::super::message_id;
use super::super::message_menu::offered;
use super::super::reactions::{emoji, react, requests};
use super::{BOB, BOB_PLACE, SERVER, listed_as, open, place, said, with_bob};
use crate::app::intent::ReactIntent;
use crate::app::view::MessageAction::{CopyText, Delete, Edit, Pin, React, Reply};

/// Connected as `role`, bob's conversation shown with his message 70 and
/// mine, 71.
fn shown_as(role: Role) -> super::super::Harness {
    let mut harness = listed_as(role, vec![with_bob(2_000, true)]);
    open(&mut harness, BOB_PLACE);
    harness.message(
        SERVER,
        ServerMessage::History(History {
            channel_id: place(BOB_PLACE),
            messages: vec![
                said(70, BOB_PLACE, (BOB, "bob"), 2_000),
                said(71, BOB_PLACE, (super::super::ME, "alice"), 2_100),
            ],
            older: HistoryState::Complete,
            newer: HistoryState::Complete,
            reactions: vec![MessageReaction {
                message_id: message_id(70),
                emoji: emoji("👍"),
                count: ReactionCount(1),
                own: OwnReaction::None,
            }],
            pins: PinnedMessages::default(),
        }),
    );
    harness
}

/// F316, F326: a member and an admin both pin bob's message, neither
/// deletes it; each deletes their own.
#[test]
fn a_member_and_an_admin_pin_and_delete_only_their_own() {
    for role in [Role::Member, Role::Admin] {
        let mut harness = shown_as(role);
        assert_eq!(
            offered(&mut harness, 70),
            [React, Reply, Pin, CopyText],
            "{role:?}"
        );
        assert_eq!(
            offered(&mut harness, 71),
            [React, Reply, Edit, Pin, CopyText, Delete],
            "{role:?}"
        );
    }
}

/// F326: an admin removes nobody's reaction in a conversation.
#[test]
fn an_admin_removes_no_reaction_in_a_conversation() {
    let mut harness = shown_as(Role::Admin);
    let state = harness.states.servers.get(&SERVER).unwrap();
    assert_eq!(state.reactions(place(BOB_PLACE), message_id(70)).len(), 1);
    let commands = react(
        &mut harness,
        ReactIntent::Clear(message_id(70), emoji("👍")),
    );
    assert!(requests(&commands).is_empty());
}
