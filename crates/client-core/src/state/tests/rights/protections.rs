//! What protects a member from whoever is not an admin (F594, F598), connected
//! or not, and where the voice is moderated (F600).

use disvoice_protocol::{Protection, Protections};

use super::*;
use crate::state::role::fixtures::{role_id, standing};

const BOB: u64 = 2;

/// Me with this right only, in front of bob, who is not connected.
fn holder(right: GivenRight, policies: Policies) -> ServerState {
    let mut state = state(Role::Member, policies, ConversationState::Open);
    state.roles = roles_with(&[right]);
    state.users.retain(|user| user.user_id != id(BOB));
    state
}

fn bob(protections: &[Protection]) -> OnlineUser {
    let mut bob = user(BOB, Role::Member);
    bob.standing.protections = Protections::new(protections.to_vec()).unwrap();
    bob
}

/// F594, F598: an admin is protected from whoever is not one, and whoever
/// manages the members from another who does; an admin acts on both. What a
/// profile tells of someone away counts as much.
#[test]
fn a_protected_member_is_left_alone() {
    let cases = [
        (
            GivenRight::ManageMembers,
            MemberGesture::Ban,
            [true, false, false],
        ),
        (
            GivenRight::ModerateVoice,
            MemberGesture::Mute,
            [true, true, false],
        ),
    ];
    let kinds = [&[][..], &[Protection::ManageMembers], &[Protection::Admin]];
    for (right, gesture, expected) in cases {
        for (protections, expected) in kinds.into_iter().zip(expected) {
            let bob = bob(protections);
            let mut state = holder(right, Policies::default());
            state.apply(&joined(BOB, VOICE));
            let away = state.may_on_known(bob.user_id, Some(&bob.standing), gesture);
            state.users.push(bob);
            let here = state.may_on(id(BOB), gesture);
            assert_eq!(
                (away, here),
                (expected, expected),
                "{gesture:?} {protections:?}"
            );
            state.roles = roles(Role::Admin);
            assert!(state.may_on(id(BOB), gesture));
        }
    }
}

/// F598: the message of an admin who is away is protected by the role it
/// shows.
#[test]
fn the_message_of_an_admin_is_left_alone() {
    let mut state = holder(GivenRight::ModerateMessages, Policies::default());
    let mut message = said(77, TEXT, (BOB, "bob"), 3_000);
    let gestures = [MessageGesture::Delete, MessageGesture::RemovePreview];
    for (role, expected) in [(Role::Member, true), (Role::Admin, false)] {
        message.author_role = role_id(role);
        for gesture in gestures {
            assert_eq!(
                state.may_on_message(&message, gesture),
                expected,
                "{role:?}"
            );
        }
    }
    state.roles = roles(Role::Admin);
    assert!(
        gestures
            .iter()
            .all(|gesture| state.may_on_message(&message, *gesture))
    );
}

/// F600: only the admins act on someone out of the voice channels that they
/// see, one where I am a guest included.
#[test]
fn the_voice_is_moderated_where_it_is_seen() {
    let reserved = Policies {
        audience: ChannelAudience::Admins,
        ..Policies::default()
    };
    for (policies, seen) in [(Policies::default(), true), (reserved, false)] {
        let mut state = holder(GivenRight::ModerateVoice, policies);
        let mut away = bob(&[]);
        away.standing = standing(Role::Member);
        state.users.push(away);
        assert!(!state.may_on(id(BOB), MemberGesture::Mute));
        state.apply(&joined(1, VOICE));
        state.apply(&joined(BOB, VOICE));
        for gesture in [
            MemberGesture::Mute,
            MemberGesture::MoveVoice,
            MemberGesture::StopShare,
            MemberGesture::StopWebcam,
        ] {
            assert_eq!(state.may_on(id(BOB), gesture), seen, "{gesture:?}");
        }
        state.roles = roles(Role::Admin);
        assert!(state.may_on(id(BOB), MemberGesture::Mute));
    }
}
