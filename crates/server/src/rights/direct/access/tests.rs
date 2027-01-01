//! Tests of who may write to whom: each couple (blocked, blocker, refusal,
//! admin, banned, disabled) for opening and for writing.

use disvoice_protocol::{ConversationKind, ConversationState, Participant, ServerRight, UserId};

use super::*;
use crate::rights::fixtures::{Rank, powers};

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

const NOBODY: Peer = Peer {
    banned: false,
    blocked: false,
    refuses: false,
};

fn direct(peer: Peer) -> Standing {
    Standing {
        kind: ConversationKind::Direct,
        features: DirectFeatures::default(),
        peer: Some(peer),
    }
}

fn all_writes() -> [Use; 2] {
    [Powers::member(), Powers::admin()].map(Use::Write)
}

/// F336: a block, either way, refuses writing with the same code as a
/// refusal; reading and taking back stay allowed.
#[test]
fn a_block_either_way_refuses_writing_only() {
    let blocked = direct(Peer {
        blocked: true,
        ..NOBODY
    });
    for what in all_writes() {
        assert_eq!(admit(blocked, what), Err(DirectRefusal::Unavailable));
    }
    assert_eq!(admit(blocked, Use::Read), Ok(()));
    assert_eq!(admit(blocked, Use::Withdraw), Ok(()));
    assert_eq!(
        ErrorCode::from(DirectRefusal::Unavailable),
        ErrorCode::DirectUnavailable
    );
}

/// F339: the refusal closes writing in a direct message, written to or
/// not, but not to an admin; reading and taking back stay allowed.
#[test]
fn a_refusal_closes_writing_but_not_to_an_admin() {
    let refuses = direct(Peer {
        refuses: true,
        ..NOBODY
    });
    assert_eq!(
        admit(refuses, Use::Write(Powers::member())),
        Err(DirectRefusal::Unavailable)
    );
    assert_eq!(admit(refuses, Use::Write(Powers::admin())), Ok(()));
    assert_eq!(admit(refuses, Use::Read), Ok(()));
    assert_eq!(admit(refuses, Use::Withdraw), Ok(()));
    assert_eq!(admit(direct(NOBODY), Use::Write(Powers::member())), Ok(()));
}

/// F332, F339: the state of a direct message for its reader: read only
/// while the other is banned, refused while they refuse and the reader is
/// not an admin; a group is always open; a block never shows.
#[test]
fn the_state_says_banned_then_refused() {
    let other = |banned, refuses| Some(Counterpart { banned, refuses });
    for role in [Powers::member(), Powers::admin()] {
        assert_eq!(state(other(true, true), role), ConversationState::ReadOnly);
        assert_eq!(state(other(false, false), role), ConversationState::Open);
        assert_eq!(state(None, role), ConversationState::Open);
    }
    assert_eq!(
        state(other(false, true), Powers::member()),
        ConversationState::Refused
    );
    assert_eq!(
        state(other(false, true), Powers::admin()),
        ConversationState::Open
    );
}

/// F332: the other member banned makes the direct message read only,
/// admin or not, before any block.
#[test]
fn a_banned_peer_makes_the_direct_message_read_only() {
    let banned = direct(Peer {
        banned: true,
        blocked: true,
        refuses: true,
    });
    for what in all_writes() {
        assert_eq!(admit(banned, what), Err(DirectRefusal::ReadOnly));
    }
    assert_eq!(admit(banned, Use::Withdraw), Ok(()));
}

/// F340: disabled direct messages refuse everything, reading and taking
/// back included; disabled groups refuse the groups only.
#[test]
fn disabled_features_refuse_everything_of_their_kind() {
    let off = DirectFeatures {
        messages: FeatureState::Disabled,
        groups: FeatureState::Enabled,
    };
    let no_groups = DirectFeatures {
        messages: FeatureState::Enabled,
        groups: FeatureState::Disabled,
    };
    for kind in [ConversationKind::Direct, ConversationKind::Group] {
        let standing = Standing {
            kind,
            features: off,
            peer: None,
        };
        for what in [Use::Read, Use::Withdraw, Use::Write(Powers::admin())] {
            assert_eq!(admit(standing, what), Err(DirectRefusal::MessagesDisabled));
        }
    }
    let group = Standing {
        kind: ConversationKind::Group,
        features: no_groups,
        peer: None,
    };
    assert_eq!(admit(group, Use::Read), Err(DirectRefusal::GroupsDisabled));
    assert_eq!(enabled(no_groups, ConversationKind::Direct), Ok(()));
}

/// F337: in a group, a block or a ban changes nothing for the others.
#[test]
fn a_group_lets_everyone_write() {
    let group = Standing {
        kind: ConversationKind::Group,
        features: DirectFeatures::default(),
        peer: None,
    };
    for what in all_writes() {
        assert_eq!(admit(group, what), Ok(()));
    }
}

/// F332, F336, F337, F339: opening a new conversation, or adding to a
/// group, for each couple.
#[test]
fn reaching_a_member_for_each_couple() {
    let free = Target {
        banned: false,
        blocks_requester: false,
        refuses: false,
    };
    let cases = [
        (free, Powers::member(), Ok(())),
        (
            Target {
                banned: true,
                ..free
            },
            Powers::admin(),
            Err(DirectRefusal::Unavailable),
        ),
        (
            Target {
                blocks_requester: true,
                ..free
            },
            Powers::admin(),
            Err(DirectRefusal::Unavailable),
        ),
        (
            Target {
                refuses: true,
                ..free
            },
            Powers::member(),
            Err(DirectRefusal::Unavailable),
        ),
        (
            Target {
                refuses: true,
                ..free
            },
            Powers::admin(),
            Ok(()),
        ),
    ];
    for (target, role, expected) in cases {
        assert_eq!(
            can_reach(target, false, role),
            expected,
            "{target:?} {role:?}"
        );
        assert_eq!(can_reach(target, true, role), Ok(()), "written: {target:?}");
    }
}

/// F339, F378: the profile says banned, refused or available, refused
/// whatever was written before, but not to an admin; a block never shows
/// there.
#[test]
fn availability_never_shows_a_block() {
    let free = Target {
        banned: false,
        blocks_requester: false,
        refuses: false,
    };
    let blocks = Target {
        blocks_requester: true,
        ..free
    };
    assert_eq!(
        availability(blocks, Powers::member()),
        DirectAvailability::Available
    );
    let banned = Target {
        banned: true,
        ..free
    };
    assert_eq!(
        availability(banned, Powers::admin()),
        DirectAvailability::Banned
    );
    let refuses = Target {
        refuses: true,
        ..free
    };
    assert_eq!(
        availability(refuses, Powers::member()),
        DirectAvailability::Refused
    );
    assert_eq!(
        availability(refuses, Powers::admin()),
        DirectAvailability::Available
    );
}

/// F335: never oneself, an admin may be blocked, 100 at most.
#[test]
fn blocks_are_bounded() {
    assert_eq!(can_block(user(1), user(1)), Err(BlockRefusal::Oneself));
    assert_eq!(can_block(user(1), user(2)), Ok(()));
    assert_eq!(within_block_limit(MAX_BLOCKED - 1), Ok(()));
    assert_eq!(within_block_limit(MAX_BLOCKED), Err(BlockRefusal::Limit));
    assert_eq!(
        ErrorCode::from(BlockRefusal::Oneself),
        ErrorCode::InvalidState
    );
    assert_eq!(
        ErrorCode::from(BlockRefusal::Limit),
        ErrorCode::BlockLimitReached
    );
}

/// F321: neither oneself nor a banned member.
#[test]
fn a_search_finds_neither_oneself_nor_the_banned() {
    assert!(can_find(user(1), user(2), false));
    assert!(!can_find(user(1), user(1), false));
    assert!(!can_find(user(1), user(2), true));
}

/// F336: the "typing" and readings stop both ways between a blocker and
/// the blocked, not with the others.
#[test]
fn activity_and_readings_stop_between_blocked_members() {
    let blocks = Blocks::new(vec![(user(1), user(2))]);
    assert!(!shares_activity(&blocks, user(1), user(2)));
    assert!(!shares_activity(&blocks, user(2), user(1)));
    assert!(shares_activity(&blocks, user(2), user(3)));
    let seen = |id| Participant {
        user_id: user(id),
        nickname: disvoice_protocol::Nickname::new("anna").unwrap(),
        avatar: None,
        joined_at: disvoice_protocol::Timestamp(0),
        seen: Some(disvoice_protocol::MessageId::new(5).unwrap()),
    };
    let participants = seen_by(user(1), &blocks, vec![seen(2), seen(3)]);
    assert_eq!(participants[0].seen, None);
    assert!(participants[1].seen.is_some());
}

/// F603: whoever does not see the members reads and takes back, in a group as
/// with one person, and nothing else, whatever their other rights; the refusal
/// says nothing of the other member, not even that they are banned.
#[test]
fn a_visitor_only_reads_and_takes_back() {
    let group = Standing {
        kind: ConversationKind::Group,
        features: DirectFeatures::default(),
        peer: None,
    };
    let banned = direct(Peer {
        banned: true,
        ..NOBODY
    });
    let blind = ServerRight::ALL
        .into_iter()
        .filter(|right| *right != ServerRight::SeeMembers)
        .map(|right| powers(Rank::With(right)));
    for powers in blind.chain([Powers::NONE]) {
        for standing in [direct(NOBODY), banned, group] {
            for what in [Use::Write(powers), Use::Unpin(powers)] {
                assert_eq!(admit(standing, what), Err(DirectRefusal::Visitor));
            }
            for what in [Use::Read, Use::Withdraw] {
                assert_eq!(admit(standing, what), Ok(()));
            }
        }
        assert_eq!(may_converse(powers), Err(DirectRefusal::Visitor));
    }
    let sees = powers(Rank::With(ServerRight::SeeMembers));
    assert_eq!(admit(group, Use::Write(sees)), Ok(()));
    assert_eq!(
        ErrorCode::from(DirectRefusal::Visitor),
        ErrorCode::Forbidden
    );
}

/// F603: nothing opens from a profile for them, and it does not say that its
/// owner is banned.
#[test]
fn a_visitor_writes_to_nobody_from_a_profile() {
    for banned in [false, true] {
        let target = Target {
            banned,
            blocks_requester: false,
            refuses: false,
        };
        let shown = availability(target, Powers::NONE);
        assert_eq!(shown, DirectAvailability::Refused);
    }
}
