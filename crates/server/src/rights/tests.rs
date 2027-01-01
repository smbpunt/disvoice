use disvoice_protocol::{ChannelType, ErrorCode};

use super::channel_fixtures::{
    open_channels, open_policy, policy_with, reserved_policy, rules_with,
};
use super::voice::guest_seat;
use super::*;
use crate::channel_settings::fixtures::{channel, lists, reserved};
use crate::channel_settings::{Level, OwnSettings};

fn public() -> ChannelPolicy {
    open_policy(HistoryMode::SinceJoin)
}

fn hidden() -> ChannelPolicy {
    reserved_policy(HistoryMode::SinceJoin)
}

/// Every action, and who may do it, in a voice channel of a server open to
/// everyone.
fn everyone() -> Vec<Action> {
    let listed = [
        ChannelAction::View,
        ChannelAction::Write,
        ChannelAction::React,
        ChannelAction::SendFiles,
        ChannelAction::Speak,
        ChannelAction::Share,
        ChannelAction::Webcam,
        ChannelAction::Launch,
    ];
    let open = rules_with(ChannelType::Voice, OwnSettings::default()).policy;
    let mut actions = vec![Action::EditMessage(Ownership::Own)];
    actions.extend(listed.map(|action| open.action(action)));
    actions
}

const BY_RIGHT: [(Action, &[ServerRight]); 8] = [
    (Action::ManageChannels, &[ServerRight::ManageChannels]),
    (Action::ClearReaction, &[ServerRight::ModerateMessages]),
    (Action::Pin, &[ServerRight::ModerateMessages]),
    (Action::ModerateVoice, &[ServerRight::ModerateVoice]),
    (Action::SpeakWithPriority, &[ServerRight::ModerateVoice]),
    (Action::ManageBans, &[ServerRight::ManageMembers]),
    (Action::ManageGifs, &[ServerRight::ManageGifs]),
    (
        Action::ListMembers,
        &[ServerRight::ManageMembers, ServerRight::GiveRoles],
    ),
];
const ADMIN_ONLY: [Action; 7] = [
    Action::SetChannels,
    Action::ManageRoles,
    Action::ManageServer,
    Action::ManageConfig,
    Action::ControlPlayback,
    Action::ManageStorage,
    Action::ManagePreviews,
];
const NOBODY: [Action; 2] = [Action::EditMessage(Ownership::Others), Action::GuestChat];

/// What only the admins do: every list empty, their own rights besides.
fn admin_only() -> Vec<Action> {
    let closed = lists(&ChannelAction::ALL.map(|action| (action, &[][..])));
    let closed = policy_with(closed);
    let listed = ChannelAction::ALL.map(|action| closed.action(action));
    ADMIN_ONLY.into_iter().chain(listed).collect()
}

fn is_allowed(powers: Powers, action: Action) -> bool {
    decide(powers, action).is_allowed()
}

fn id(value: u64) -> MessageId {
    MessageId::new(value).unwrap()
}

fn viewer(powers: Powers) -> Viewer {
    Viewer::new(powers)
}

/// This channel, as someone whose floor is this one reaches it.
fn since(floor: u64, policy: ChannelPolicy) -> ChannelPolicy {
    policy.reached(Some(HistoryFloor::new(floor)))
}

/// F598: each action with no role but everybody's, with that of the members,
/// with each right alone and as an admin.
#[test]
fn rights_table() {
    let ranks = [fixtures::Rank::Visitor, fixtures::Rank::Member];
    let rights = ServerRight::ALL.map(fixtures::Rank::With);
    let admin = Powers::admin();
    for rank in ranks.into_iter().chain(rights) {
        let powers = fixtures::powers(rank);
        for action in everyone() {
            assert!(is_allowed(powers, action), "{rank:?} {action:?}");
            assert!(is_allowed(admin, action), "{action:?}");
        }
        for (action, rights) in BY_RIGHT {
            let given = rights.iter().any(|right| powers.has(*right));
            assert_eq!(is_allowed(powers, action), given, "{rank:?} {action:?}");
            assert!(is_allowed(admin, action), "{action:?}");
        }
        for action in admin_only() {
            assert!(!is_allowed(powers, action), "{rank:?} {action:?}");
            assert!(is_allowed(admin, action), "{action:?}");
        }
        for action in NOBODY {
            assert!(!is_allowed(powers, action), "{rank:?} {action:?}");
            assert!(!is_allowed(admin, action), "{action:?}");
        }
    }
}

/// Whoever is not known has no right, not even those of everybody.
#[test]
fn nothing_is_open_to_nobody() {
    let by_right = BY_RIGHT.map(|(action, _)| action);
    let all = everyone().into_iter().chain(admin_only()).chain(by_right);
    for action in all.filter(|action| *action != Action::EditMessage(Ownership::Own)) {
        assert!(!is_allowed(Powers::NONE, action), "{action:?}");
    }
}

/// The reason comes with the decision: the role that gives the right, or what
/// is missing.
#[test]
fn a_decision_says_why() {
    let moderator = fixtures::Rank::With(ServerRight::ModerateMessages);
    let role = moderator.role().unwrap();
    assert_eq!(
        decide(fixtures::powers(moderator), Action::Pin),
        Decision::Allowed(Why::Role(role))
    );
    assert_eq!(
        decide(Powers::member(), Action::Pin),
        Decision::Denied(WhyNot::Right(ServerRight::ModerateMessages))
    );
    assert_eq!(
        decide(Powers::admin(), Action::Pin),
        Decision::Allowed(Why::Role(fixtures::id(fixtures::ADMIN)))
    );
    let refused = decide(Powers::member(), hidden().action(ChannelAction::View));
    let why = WhyNot::NotListed {
        action: ChannelAction::View,
        level: Level::Channel,
    };
    assert_eq!(refused, Decision::Denied(why));
    assert_eq!(
        decide(Powers::member(), Action::ManageRoles),
        Decision::Denied(WhyNot::AdminsOnly)
    );
}

/// F108 to F111, F119: refusal as `forbidden`, never as `not_found`.
#[test]
fn voice_and_share_refusals_are_forbidden() {
    let share = policy_with(lists(&[(ChannelAction::Share, &[])]));
    for action in [
        Action::ModerateVoice,
        share.action(ChannelAction::Share),
        Action::GuestChat,
    ] {
        let denied = authorize(Powers::member(), action).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden, "{action:?}");
    }
}

/// F110: a member moved into a reserved channel sees this channel and its
/// voice, not its chat; an admin is never invited.
#[test]
fn guest_sees_the_voice_of_a_reserved_channel_but_not_its_chat() {
    let reserved = ChannelId::new(2).unwrap();
    let other = ChannelId::new(3).unwrap();
    assert_eq!(
        guest_seat(Powers::member(), reserved, &hidden()),
        Some(reserved)
    );
    assert_eq!(guest_seat(Powers::admin(), reserved, &hidden()), None);
    assert_eq!(guest_seat(Powers::member(), reserved, &public()), None);
    let guest = Viewer {
        guest: Some(reserved),
        ..viewer(Powers::member())
    };
    assert!(can_see_voice(guest, reserved, &hidden()));
    assert!(!can_see_voice(guest, other, &hidden()));
    assert!(!can_read_message(guest, hidden(), id(5)));
    assert!(!can_read_chat(guest, hidden()));
    assert!(can_read_chat(guest, public()));
    assert_eq!(hidden_action(guest, reserved, hidden()), Action::GuestChat);
    assert_eq!(
        hidden_action(guest, other, hidden()),
        hidden().action(ChannelAction::View)
    );
    let member = viewer(Powers::member());
    assert_eq!(
        hidden_action(member, reserved, hidden()),
        hidden().action(ChannelAction::View)
    );
}

#[test]
fn hidden_channel_is_not_found_other_refusals_are_forbidden() {
    let denied = authorize(Powers::member(), hidden().action(ChannelAction::View)).unwrap_err();
    assert_eq!(ErrorCode::from(denied), ErrorCode::NotFound);
    for action in [Action::ManageServer, Action::ManageConfig] {
        let denied = authorize(Powers::member(), action).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
    }
}

/// F210, F217: removing an emoji for everyone and pinning are refused to a
/// member with `forbidden`.
#[test]
fn clearing_reactions_and_pinning_are_forbidden_to_members() {
    for action in [Action::ClearReaction, Action::Pin] {
        let denied = authorize(Powers::member(), action).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden, "{action:?}");
        assert!(authorize(Powers::admin(), action).is_ok());
    }
}

#[test]
fn nobody_edits_the_message_of_another() {
    for powers in [Powers::member(), Powers::admin()] {
        assert!(!is_allowed(powers, Action::EditMessage(Ownership::Others)));
    }
}

#[test]
fn message_rights_depend_on_the_author() {
    let alice = UserId::new(1).unwrap();
    let bob = UserId::new(2).unwrap();
    assert_eq!(Ownership::of(alice, alice), Ownership::Own);
    assert_eq!(Ownership::of(alice, bob), Ownership::Others);
}

/// F34, F598: another's message is deleted by whoever moderates the messages,
/// that of an admin by an admin alone.
#[test]
fn a_message_is_deleted_by_its_author_or_a_moderator() {
    use fixtures::Rank;

    let user = |id| UserId::new(id).unwrap();
    let roles = fixtures::roles_of(&[
        (1, Rank::Member),
        (2, Rank::Admin),
        (3, Rank::With(ServerRight::ModerateMessages)),
    ]);
    let deletes = |by, author| {
        let gesture = Gesture::DeleteMessage;
        authorize_on_message(&roles, (user(by), user(author)), public(), gesture).is_ok()
    };
    assert!(deletes(1, 1));
    assert!(!deletes(1, 3));
    assert!(deletes(3, 1));
    assert!(!deletes(3, 2), "an admin is protected");
    assert!(deletes(2, 1) && deletes(2, 3));
}

#[test]
fn messages_before_arrival_are_hidden_in_since_join_only() {
    let member = viewer(Powers::member());
    let since_join = since(10, public());
    assert!(!can_read_message(member, since_join, id(10)));
    assert!(can_read_message(member, since_join, id(11)));
    let full = since(10, full());
    assert!(can_read_message(member, full, id(1)));
    assert_eq!(readable_floor(full), Some(HistoryFloor::BEGINNING));
    assert_eq!(readable_floor(since_join), Some(HistoryFloor::new(10)));
}

/// F608: whatever the history and the role, whoever has no access of their own
/// to a channel reads nothing of it, not even what it will hold.
#[test]
fn without_an_access_nothing_is_readable() {
    for policy in [public(), full(), hidden()] {
        for policy in [policy, policy.reached(None), since(0, policy).reached(None)] {
            assert_eq!(readable_floor(policy), None);
            for powers in [Powers::member(), Powers::admin()] {
                let read = can_read_message(viewer(powers), policy, id(u64::MAX >> 1));
                assert!(!read, "{policy:?}");
            }
        }
    }
}

/// Channel open to everyone, whose history is read whole.
fn full() -> ChannelPolicy {
    ChannelPolicy {
        history: HistoryMode::Full,
        ..public()
    }
}

#[test]
fn reserved_messages_reach_admins_only() {
    let full_reserved = ChannelPolicy {
        history: HistoryMode::Full,
        ..hidden()
    };
    assert!(!can_read_message(
        viewer(Powers::member()),
        since(0, full_reserved),
        id(5)
    ));
    assert!(can_read_message(
        viewer(Powers::admin()),
        since(0, full_reserved),
        id(5)
    ));
    // The floor also applies to admins.
    assert!(!can_read_message(
        viewer(Powers::admin()),
        since(9, hidden()),
        id(5)
    ));
}

#[test]
fn layout_is_filtered_by_role() {
    let text = |id, own| channel(id, ChannelType::Text, own);
    let channels = open_channels(vec![
        text(1, OwnSettings::default()),
        text(2, reserved()),
        text(3, OwnSettings::default()),
    ]);
    let ids = |viewer| -> Vec<u64> {
        let seen = visible_layout(viewer, &channels).channels;
        seen.iter().map(|channel| channel.id.get()).collect()
    };
    assert_eq!(ids(viewer(Powers::member())), [1, 3]);
    assert_eq!(ids(viewer(Powers::admin())), [1, 2, 3]);
    let guest = Viewer {
        guest: ChannelId::new(2).ok(),
        ..viewer(Powers::member())
    };
    assert_eq!(ids(guest), [1, 2, 3]);
}

fn quoted(id: u64) -> Reply {
    Reply::Available {
        message_id: MessageId::new(id).unwrap(),
        author_id: UserId::new(1).unwrap(),
        author_nickname: disvoice_protocol::Nickname::new("alice").unwrap(),
        content: disvoice_protocol::QuotedContent::text(
            disvoice_protocol::MessageBody::new("**cité**").unwrap(),
        ),
    }
}

/// F213, F55: the quoted text goes only to whoever can read it; a deleted
/// message stays `unavailable` for everyone.
#[test]
fn a_quote_is_shown_only_to_readers_of_the_quoted_message() {
    let (newcomer, veteran) = (viewer(Powers::admin()), viewer(Powers::member()));
    let (late, early) = (since(5, public()), since(0, public()));
    assert_eq!(quote_for(newcomer, late, quoted(5)), Reply::Unavailable);
    assert_eq!(quote_for(newcomer, late, quoted(6)), quoted(6));
    assert_eq!(quote_for(veteran, early, quoted(5)), quoted(5));
    assert_eq!(quote_for(newcomer, since(5, full()), quoted(5)), quoted(5));
    let hidden = since(0, hidden());
    assert_eq!(quote_for(veteran, hidden, quoted(9)), Reply::Unavailable);
    for reader in [newcomer, veteran] {
        assert_eq!(
            quote_for(reader, since(0, full()), Reply::Unavailable),
            Reply::Unavailable
        );
    }
}
