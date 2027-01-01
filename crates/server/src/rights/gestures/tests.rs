//! Tests of what one does against someone: every gesture against every rank
//! (F594, F598, F600).

use disvoice_protocol::ErrorCode;

use super::*;
use crate::rights::fixtures::{
    ADMIN, EVERYONE, MEMBER, Rank, VISITOR, custom, id, roles_of, with_built_in,
};

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// Every gesture on a member, with the right that allows it.
const GESTURES: [(Gesture, ServerRight); 11] = [
    (Gesture::DeleteMessage, ServerRight::ModerateMessages),
    (Gesture::RemovePreview, ServerRight::ModerateMessages),
    (Gesture::Mute, ServerRight::ModerateVoice),
    (Gesture::Move, ServerRight::ModerateVoice),
    (Gesture::RemoveFromVoice, ServerRight::ModerateVoice),
    (Gesture::StopVideo, ServerRight::ModerateVoice),
    (Gesture::Rename, ServerRight::ManageMembers),
    (Gesture::ClearProfile, ServerRight::ManageMembers),
    (Gesture::RemoveAvatar, ServerRight::ManageMembers),
    (Gesture::Kick, ServerRight::ManageMembers),
    (Gesture::Ban, ServerRight::ManageMembers),
];

/// Met everywhere: whoever acts sees the target, with or without the right to
/// see the members.
const MET: Met = Met {
    in_voice: true,
    read: true,
};

fn ranks() -> impl Iterator<Item = Rank> {
    let first = [Rank::Visitor, Rank::Member, Rank::Admin];
    first.into_iter().chain(ServerRight::ALL.map(Rank::With))
}

/// What a first user of this rank gets against a second one.
fn outcome(by: Rank, target: Rank, gesture: Gesture) -> Result<(), WhyNot> {
    let roles = roles_of(&[(1, by), (2, target)]);
    let done = roles.act_on(user(1), (user(2), MET), gesture);
    done.map(|_| ()).map_err(|denied| denied.why)
}

/// F598: the whole table, each gesture × the rank of who acts × that of the
/// target. Without the right, always the same refusal, whoever the target; an
/// admin is protected from all but the admins; whoever manages the members is
/// protected from those who do it too, for these gestures alone.
#[test]
fn every_gesture_against_every_rank() {
    for (gesture, right) in GESTURES {
        for by in ranks() {
            for target in ranks() {
                let expected = if by == Rank::Admin {
                    Ok(())
                } else if by != Rank::With(right) {
                    Err(WhyNot::Right(right))
                } else if target == Rank::Admin {
                    Err(WhyNot::Protected(Protection::Admin))
                } else if right == ServerRight::ManageMembers && target == Rank::With(right) {
                    Err(WhyNot::Protected(Protection::ManageMembers))
                } else {
                    Ok(())
                };
                let done = outcome(by, target, gesture);
                assert_eq!(done, expected, "{gesture:?} by {by:?} on {target:?}");
            }
        }
    }
}

/// F594: the same table for giving and taking back each role. Never a right
/// one does not have, never the admin role, and the roles of another who gives
/// roles are not taken back.
#[test]
fn every_role_given_and_taken_against_every_rank() {
    let handed = || ranks().filter(|rank| *rank != Rank::Visitor);
    for (role, by, target) in handed()
        .flat_map(|role| ranks().flat_map(move |by| ranks().map(move |target| (role, by, target))))
    {
        let role_id = role.role().unwrap();
        for gesture in [Gesture::GiveRole(role_id), Gesture::TakeRole(role_id)] {
            let gives = Rank::With(ServerRight::GiveRoles);
            let expected = if by == Rank::Admin {
                Ok(())
            } else if by != gives {
                Err(WhyNot::Right(ServerRight::GiveRoles))
            } else if role == Rank::Admin {
                Err(WhyNot::AdminsOnly)
            } else if role == Rank::Member {
                // The members see the others, which this right does not give.
                Err(WhyNot::Stronger(ServerRight::SeeMembers))
            } else if role != gives {
                let Rank::With(right) = role else {
                    unreachable!("the others are above");
                };
                Err(WhyNot::Stronger(right))
            } else if target == Rank::Admin {
                Err(WhyNot::Protected(Protection::Admin))
            } else if target == gives && gesture == Gesture::TakeRole(role_id) {
                Err(WhyNot::Protected(Protection::GiveRoles))
            } else {
                Ok(())
            };
            let done = outcome(by, target, gesture);
            assert_eq!(done, expected, "{gesture:?} by {by:?} on {target:?}");
        }
    }
}

/// F594: a right that a role has from its parent counts like its own, on both
/// sides; two roles of the giver add up.
#[test]
fn inherited_rights_count_when_a_role_is_given() {
    let list = with_built_in(vec![
        custom(5, 6, &[]),
        custom(6, EVERYONE, &[ServerRight::ManageGifs]),
        custom(7, EVERYONE, &[ServerRight::GiveRoles]),
        custom(8, 7, &[]),
    ]);
    let gives = |held: &[u64], role| {
        let given = held.iter().map(|held| (user(1), Some(id(*held))));
        let roles = Roles::new(list.clone(), given.chain([(user(2), None)]));
        let done = roles.act_on(user(1), (user(2), MET), Gesture::GiveRole(id(role)));
        done.map(|_| ()).map_err(|denied| denied.why)
    };
    let stronger = Err(WhyNot::Stronger(ServerRight::ManageGifs));
    // The role 5 gives nothing by itself: its parent does.
    assert_eq!(gives(&[7], 5), stronger);
    assert_eq!(gives(&[8], 5), stronger);
    assert_eq!(gives(&[8], 7), Ok(()), "the right comes from the parent");
    assert_eq!(gives(&[7, 5], 6), Ok(()), "two roles");
    assert_eq!(gives(&[5], 7), Err(WhyNot::Right(ServerRight::GiveRoles)));
}

/// F593: nobody is given what everyone has or what is computed, admins
/// included; a role that is gone is `not_found`.
#[test]
fn the_visitor_and_everyone_are_never_given() {
    for by in [Rank::Admin, Rank::With(ServerRight::GiveRoles)] {
        for role in [VISITOR, EVERYONE] {
            for gesture in [Gesture::GiveRole, Gesture::TakeRole] {
                let done = outcome(by, Rank::Member, gesture(id(role)));
                assert_eq!(done, Err(WhyNot::NeverGiven), "{by:?} {role}");
            }
        }
        let gone = outcome(by, Rank::Member, Gesture::GiveRole(id(99)));
        assert_eq!(gone, Err(WhyNot::UnknownRole), "{by:?}");
    }
    assert_eq!(ErrorCode::from(WhyNot::NeverGiven), ErrorCode::InvalidState);
    assert_eq!(ErrorCode::from(WhyNot::UnknownRole), ErrorCode::NotFound);
}

/// Each gesture against oneself, for a member, for whoever has the right and
/// for an admin.
#[test]
fn every_gesture_against_oneself() {
    for (gesture, right) in GESTURES {
        for by in [Rank::Member, Rank::With(right), Rank::Admin] {
            let roles = roles_of(&[(1, by)]);
            let done = roles.act_on(user(1), (user(1), MET), gesture);
            let done = done.map_err(|denied| denied.why);
            let expected = match gesture {
                Gesture::DeleteMessage
                | Gesture::RemovePreview
                | Gesture::StopVideo
                | Gesture::Rename
                | Gesture::RemoveAvatar => Ok(Why::Own),
                _ if by == Rank::Member => Err(WhyNot::Right(right)),
                Gesture::Mute | Gesture::Move | Gesture::RemoveFromVoice => Err(WhyNot::Oneself),
                Gesture::Kick | Gesture::Ban => Err(WhyNot::LosingOneself),
                _ if by == Rank::Admin => Ok(Why::Role(id(ADMIN))),
                _ => Err(WhyNot::Protected(Protection::ManageMembers)),
            };
            assert_eq!(done, expected, "{gesture:?} by {by:?}");
        }
    }
}

/// F594: nobody changes their own roles but an admin, not even to lose one.
#[test]
fn only_an_admin_changes_their_own_roles() {
    let role = Rank::With(ServerRight::GiveRoles);
    let roles = roles_of(&[(1, role), (2, Rank::Admin)]);
    let held = role.role().unwrap();
    for gesture in [Gesture::GiveRole(held), Gesture::TakeRole(held)] {
        let done = roles.act_on(user(1), (user(1), MET), gesture);
        assert_eq!(done.unwrap_err().why, WhyNot::Oneself);
        assert!(roles.act_on(user(2), (user(2), MET), gesture).is_ok());
    }
    let own = Gesture::GiveRole(id(MEMBER));
    assert!(roles.act_on(user(2), (user(2), MET), own).is_ok());
}

/// F600: the right is judged first, whether the target exists or not; then
/// someone unknown answers like someone away.
#[test]
fn an_unknown_target_is_only_told_to_whoever_has_the_right() {
    for (gesture, right) in GESTURES {
        let ask = |by| {
            let roles = roles_of(&[(1, by), (2, Rank::Member)]);
            let code = |target| {
                let done = roles.act_on(user(1), (user(target), MET), gesture);
                done.map(|_| ()).map_err(ErrorCode::from)
            };
            (code(2), code(9))
        };
        let refused = || Err(ErrorCode::Forbidden);
        assert_eq!(ask(Rank::Member), (refused(), refused()), "{gesture:?}");
        let (admin, other) = match gesture {
            Gesture::Move | Gesture::RemoveFromVoice => {
                (ErrorCode::InvalidState, ErrorCode::InvalidState)
            }
            Gesture::Mute => (ErrorCode::NotFound, ErrorCode::InvalidState),
            _ => (ErrorCode::NotFound, ErrorCode::NotFound),
        };
        assert_eq!(ask(Rank::Admin), (Ok(()), Err(admin)), "{gesture:?}");
        assert_eq!(ask(Rank::With(right)), (Ok(()), Err(other)), "{gesture:?}");
    }
}

/// An unknown identity does nothing, not even to itself.
#[test]
fn an_unknown_identity_does_nothing() {
    let roles = roles_of(&[(2, Rank::Member)]);
    for (gesture, _) in GESTURES {
        for target in [1, 2] {
            let done = roles.act_on(user(1), (user(target), MET), gesture);
            assert_eq!(done.unwrap_err().why, WhyNot::UnknownIdentity);
        }
    }
}

/// F602, X204: whoever has the right but sees neither the members nor this one
/// gets the answer of an identity that does not exist, word for word. Reading
/// someone is enough for their messages only; the staff is always seen.
#[test]
fn a_stranger_answers_like_nobody() {
    for (gesture, right) in GESTURES {
        let by = Rank::With(right);
        let on = |target, met| {
            let roles = roles_of(&[(1, by), (2, Rank::Member), (3, Rank::Admin)]);
            let done = roles.act_on(user(1), (user(target), met), gesture);
            done.map(|_| ()).map_err(|denied| denied.why)
        };
        let nobody = on(9, MET);
        assert!(nobody.is_err(), "{gesture:?}");
        assert_eq!(on(2, Met::NOWHERE), nobody, "{gesture:?}");
        let reached = matches!(gesture, Gesture::DeleteMessage | Gesture::RemovePreview);
        let read = if reached { Ok(()) } else { nobody };
        assert_eq!(on(2, Met::READ), read, "{gesture:?}");
        assert_eq!(on(2, Met::in_voice(true)), Ok(()), "{gesture:?}");
        let admin = Err(WhyNot::Protected(Protection::Admin));
        assert_eq!(on(3, Met::NOWHERE), admin, "{gesture:?}");
    }
    let gives = Rank::With(ServerRight::GiveRoles);
    let roles = roles_of(&[(1, gives), (2, Rank::Member)]);
    let role = Gesture::GiveRole(gives.role().unwrap());
    let on = |target| roles.act_on(user(1), (user(target), Met::READ), role);
    assert_eq!(on(2).unwrap_err().why, on(9).unwrap_err().why);
}
