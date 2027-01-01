//! The table of today's rights: those of the server, what protects a member,
//! the lists of a channel, and what a conversation takes.

use disvoice_protocol::{
    Bitrate, ChannelAction as Listed, ChannelId, ChannelKind, ChannelType, ConversationList,
    ConversationState, DirectEvent, HistoryState, RequestId, ServerRight as GivenRight,
};

use super::*;
use crate::state::controls::DirectChoice;
use crate::state::conversations::fixtures::{direct, group, participant, said};
use crate::state::rights::ChannelAction::{
    ClearReaction, ControlPlayback, LaunchPlayback, MentionEveryone, Pin, React, SendFiles,
    ShareScreen, TurnWebcamOn, Unpin, Write,
};
use crate::state::rights::fixtures::{starting, without};
use crate::state::rights::{ChannelAction, MemberGesture, MessageGesture, ServerRight};
use crate::state::role::fixtures::{role_id, roles, roles_with};

mod protections;

const TEXT: u64 = 1;
const VOICE: u64 = 3;
/// Direct message with bob (2).
const DIRECT: u64 = 40;
const GROUP: u64 = 50;
const UNKNOWN: u64 = 99;

const ACTIONS: [ChannelAction; 11] = [
    Write,
    React,
    SendFiles,
    MentionEveryone,
    ShareScreen,
    TurnWebcamOn,
    LaunchPlayback,
    ControlPlayback,
    Pin,
    Unpin,
    ClearReaction,
];

/// The voice channel, as the server tells it to someone of this role whom
/// these lists leave out.
fn voice(role: Role, left_out: &[Listed]) -> ChannelInfo {
    ChannelInfo {
        kind: ChannelKind::Voice {
            bitrate: Bitrate::DEFAULT,
        },
        can: without(starting(role, ChannelType::Voice), left_out),
        ..channel(VOICE)
    }
}

/// Me (1), of this role, with a text channel, the voice channel, a direct
/// message in this state and a group.
fn state(role: Role, left_out: &[Listed], with_bob: ConversationState) -> ServerState {
    let mut welcome = welcome();
    welcome.server.roles = roles(role);
    let mut text = channel(TEXT);
    text.can = starting(role, ChannelType::Text);
    welcome.server.channels = vec![text, voice(role, left_out)];
    let mut state = ServerState::from_welcome(&welcome);
    let pair = (participant(1, "moi"), participant(2, "bob"));
    let mut parts = direct(DIRECT, pair, 2_000, (None, 0)).into_parts();
    parts.state = with_bob;
    let with_bob = disvoice_protocol::Conversation::new(parts).unwrap();
    state.apply(&ServerMessage::Direct(DirectEvent::Conversations {
        request_id: RequestId(1),
        conversations: ConversationList::new(vec![with_bob, group(GROUP, participant(1, "moi"))])
            .unwrap(),
        state: HistoryState::Complete,
    }));
    state
}

fn open(role: Role) -> ServerState {
    state(role, &[], ConversationState::Open)
}

fn granted(state: &ServerState, place: u64) -> Vec<ChannelAction> {
    let place: ChannelId = id(place);
    let mut actions = ACTIONS.to_vec();
    actions.retain(|action| state.may_in(place, *action));
    actions
}

/// An admin has every right of the server, whoever has no role none.
#[test]
fn the_rights_of_the_server_are_those_of_an_admin() {
    for right in [
        ServerRight::ModerateMessages,
        ServerRight::ModerateVoice,
        ServerRight::ManageMembers,
        ServerRight::ManageGifs,
        ServerRight::Administer,
    ] {
        assert!(open(Role::Admin).may(right), "{right:?}");
        assert!(!open(Role::Member).may(right), "{right:?}");
    }
}

/// Each place, by role, every list as on a server open to everyone.
#[test]
fn what_each_place_lets_each_role_do() {
    let member = open(Role::Member);
    let admin = open(Role::Admin);
    assert_eq!(granted(&member, TEXT), [Write, React, SendFiles]);
    assert_eq!(
        granted(&admin, TEXT),
        [
            Write,
            React,
            SendFiles,
            MentionEveryone,
            ControlPlayback,
            Pin,
            Unpin,
            ClearReaction
        ]
    );
    assert_eq!(
        granted(&member, VOICE),
        [
            Write,
            React,
            SendFiles,
            ShareScreen,
            TurnWebcamOn,
            LaunchPlayback
        ]
    );
    assert_eq!(granted(&admin, VOICE), ACTIONS);
    // F316, F317, F326: the participants pin and send files, nobody moderates.
    for place in [DIRECT, GROUP] {
        let participant = [Write, React, SendFiles, Pin, Unpin];
        assert_eq!(granted(&member, place), participant);
        let mut of_admin = granted(&admin, place);
        // Nothing plays in a conversation: never asked there.
        of_admin.retain(|action| *action != ControlPlayback);
        assert_eq!(of_admin, participant);
    }
    // Nothing in a place I do not know.
    for state in [&member, &admin] {
        for action in [
            Write,
            React,
            SendFiles,
            ShareScreen,
            TurnWebcamOn,
            LaunchPlayback,
        ] {
            assert!(!state.may_in(id(UNKNOWN), action), "{action:?}");
        }
    }
}

/// F119, F236, F469, F541, F604, F605: each list decides for its own action
/// only, as the server says it, for an admin too.
#[test]
fn each_list_of_a_channel_decides_for_its_action() {
    for (action, listed) in [
        (Write, Listed::Write),
        (React, Listed::React),
        (SendFiles, Listed::SendFiles),
        (MentionEveryone, Listed::MentionEveryone),
        (ShareScreen, Listed::Share),
        (TurnWebcamOn, Listed::Webcam),
        (LaunchPlayback, Listed::Launch),
    ] {
        for role in [Role::Member, Role::Admin] {
            let mut expected = granted(&open(role), VOICE);
            expected.retain(|other| *other != action);
            let left_out = state(role, &[listed], ConversationState::Open);
            assert_eq!(granted(&left_out, VOICE), expected, "{role:?} {listed:?}");
        }
    }
}

/// F606: whoever the list names controls what plays where they are; from
/// outside, the admins only.
#[test]
fn the_list_lets_its_roles_control_from_inside() {
    let named = |role| {
        let mut state = open(role);
        for info in &mut state.channels {
            info.can = starting(Role::Admin, info.kind.channel_type());
        }
        state
    };
    for (role, listed, outside, inside) in [
        (Role::Member, open(Role::Member), false, false),
        (Role::Member, named(Role::Member), false, true),
        (Role::Admin, open(Role::Admin), true, true),
    ] {
        let mut state = listed;
        assert_eq!(
            state.may_in(id(VOICE), ControlPlayback),
            outside,
            "{role:?}"
        );
        state.apply(&joined(1, VOICE));
        assert_eq!(state.may_in(id(VOICE), ControlPlayback), inside, "{role:?}");
    }
}

/// F332, F336, F339: a closed direct message takes nothing more, an admin's
/// included; unpinning stays, and so do files, which leave with a message.
#[test]
fn a_closed_direct_message_takes_nothing_more() {
    for role in [Role::Member, Role::Admin] {
        let mut blocked = open(role);
        blocked.chosen(DirectChoice::Block(id(2)));
        let closed = |with_bob| state(role, &[], with_bob);
        for state in [
            blocked,
            closed(ConversationState::ReadOnly),
            closed(ConversationState::Refused),
        ] {
            for action in [Write, React, Pin] {
                assert!(!state.may_in(id(DIRECT), action), "{role:?} {action:?}");
            }
            for action in [Unpin, SendFiles] {
                assert!(state.may_in(id(DIRECT), action), "{role:?} {action:?}");
            }
            for action in [Write, React] {
                assert!(state.may_in(id(GROUP), action) && state.may_in(id(TEXT), action));
            }
        }
    }
}

/// F108 to F111, F310: an admin acts on the others, nobody on themself.
#[test]
fn an_admin_acts_on_the_others_only() {
    let (me, bob) = (id(1), id(2));
    for gesture in [
        MemberGesture::Mute,
        MemberGesture::MoveVoice,
        MemberGesture::StopShare,
        MemberGesture::StopWebcam,
        MemberGesture::Kick,
        MemberGesture::Ban,
        MemberGesture::Rename,
        MemberGesture::CleanProfile,
        MemberGesture::GiveRole(role_id(Role::Admin)),
        MemberGesture::TakeRole(role_id(Role::Admin)),
    ] {
        for (role, on_bob) in [(Role::Member, false), (Role::Admin, true)] {
            let state = open(role);
            assert_eq!(state.may_on(bob, gesture), on_bob, "{role:?} {gesture:?}");
            assert!(!state.may_on(me, gesture), "{role:?} {gesture:?}");
        }
    }
}

/// F33, F34, F326, F394, F395: mine always; those of others, an admin's in a
/// channel only: nobody moderates a conversation, its previews included.
#[test]
fn a_message_is_its_author_s_and_an_admin_s() {
    use MessageGesture::{Delete, RemovePreview};
    let cases = [
        (Role::Member, TEXT, Delete, false),
        (Role::Member, TEXT, RemovePreview, false),
        (Role::Member, DIRECT, Delete, false),
        (Role::Member, DIRECT, RemovePreview, false),
        (Role::Admin, TEXT, Delete, true),
        (Role::Admin, TEXT, RemovePreview, true),
        (Role::Admin, DIRECT, Delete, false),
        (Role::Admin, DIRECT, RemovePreview, false),
        (Role::Admin, GROUP, Delete, false),
        (Role::Admin, GROUP, RemovePreview, false),
    ];
    for (role, place, gesture, of_others) in cases {
        let state = open(role);
        let may = |author| state.may_on_message(&said(77, place, author, 3_000), gesture);
        assert!(may((1, "moi")), "{role:?} {place} {gesture:?}");
        assert_eq!(may((2, "bob")), of_others, "{role:?} {place} {gesture:?}");
    }
}

/// F598: each right given by a role opens what is its own, and nothing more;
/// the administration stays with the admins.
#[test]
fn each_right_opens_its_own() {
    let own = [
        (
            GivenRight::ModerateMessages,
            Some(ServerRight::ModerateMessages),
        ),
        (GivenRight::ModerateVoice, Some(ServerRight::ModerateVoice)),
        (GivenRight::ManageMembers, Some(ServerRight::ManageMembers)),
        (GivenRight::ManageGifs, Some(ServerRight::ManageGifs)),
        (
            GivenRight::ManageChannels,
            Some(ServerRight::ManageChannels),
        ),
        (GivenRight::GiveRoles, Some(ServerRight::GiveRoles)),
        (GivenRight::SeeMembers, Some(ServerRight::SeeMembers)),
    ];
    for (given, opened) in own {
        let mut state = open(Role::Member);
        state.roles = roles_with(&[given]);
        for right in [
            ServerRight::ModerateMessages,
            ServerRight::ModerateVoice,
            ServerRight::ManageMembers,
            ServerRight::ManageGifs,
            ServerRight::ManageChannels,
            ServerRight::GiveRoles,
            ServerRight::SeeMembers,
            ServerRight::Administer,
        ] {
            assert_eq!(
                state.may(right),
                opened == Some(right),
                "{given:?} {right:?}"
            );
        }
        // The server told of no role to give.
        let give = MemberGesture::GiveRole(role_id(Role::Admin));
        assert!(!state.may_on(id(2), give), "{given:?}");
    }
}
