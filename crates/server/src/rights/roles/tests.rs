//! Tests of the roles: rights inherited, visitors, what is told of them.

use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures::{channel, open_layout};
use crate::rights::{Channels, decide};
use disvoice_protocol::{Access, Protection, RoleIds};
use disvoice_protocol::{ChannelAction, ChannelId, ChannelType};

use super::fixtures::{ADMIN, EVERYONE, MEMBER, VISITOR, custom, id, initial, with_built_in};
use super::*;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// Roles given to user 1.
fn holding(list: Vec<Role>, given: &[u64]) -> Roles {
    let lines = given.iter().map(|role| (user(1), Some(id(*role))));
    Roles::new(list, lines.chain([(user(1), None)]))
}

fn rights(roles: &Roles) -> Vec<ServerRight> {
    let powers = roles.powers_of(user(1)).unwrap();
    let all = ServerRight::ALL.into_iter();
    all.filter(|right| powers.has(*right)).collect()
}

/// F592: a role has the rights of its parent, and of the parent of its
/// parent; not the other way round.
#[test]
fn a_role_has_the_rights_of_its_parents() {
    let list = with_built_in(vec![
        custom(5, 6, &[ServerRight::ManageGifs]),
        custom(6, 7, &[ServerRight::ManageMembers]),
        custom(7, EVERYONE, &[ServerRight::ManageChannels]),
    ]);
    let of = |role| rights(&holding(list.clone(), &[role]));
    assert_eq!(of(7), [ServerRight::ManageChannels]);
    assert_eq!(
        of(6),
        [ServerRight::ManageChannels, ServerRight::ManageMembers]
    );
    let all = [
        ServerRight::ManageChannels,
        ServerRight::ManageMembers,
        ServerRight::ManageGifs,
    ];
    assert_eq!(of(5), all);
}

/// F593: with two roles, the rights of both; the reason names the highest one
/// that gives each.
#[test]
fn two_roles_add_up() {
    let list = with_built_in(vec![
        custom(5, EVERYONE, &[ServerRight::ManageGifs]),
        custom(
            6,
            EVERYONE,
            &[ServerRight::ManageGifs, ServerRight::ModerateVoice],
        ),
    ]);
    let roles = holding(list, &[6, 5]);
    assert_eq!(
        rights(&roles),
        [ServerRight::ModerateVoice, ServerRight::ManageGifs]
    );
    let powers = roles.powers_of(user(1)).unwrap();
    let why = |right| powers.server(right);
    let thanks = |role| crate::rights::Decision::Allowed(crate::rights::Why::Role(id(role)));
    assert_eq!(why(ServerRight::ManageGifs), thanks(5));
    assert_eq!(why(ServerRight::ModerateVoice), thanks(6));
}

/// F593: a right given to everybody reaches everyone, visitors and children of
/// any role included, but whoever is unknown.
#[test]
fn everybody_has_the_rights_of_everyone() {
    let mut list = initial();
    let everyone = list.last_mut().unwrap();
    everyone.rights = OwnRights::of(&[ServerRight::SeeMembers]);
    for given in [&[][..], &[MEMBER], &[MEMBER, ADMIN]] {
        let roles = holding(list.clone(), given);
        let powers = roles.powers_of(user(1)).unwrap();
        assert!(powers.has(ServerRight::SeeMembers), "{given:?}");
        assert!(roles.powers_of(user(2)).is_none());
    }
}

/// F593: an admin has every right, given nowhere.
#[test]
fn an_admin_has_every_right() {
    let roles = holding(initial(), &[ADMIN]);
    assert_eq!(rights(&roles), ServerRight::ALL);
    assert!(roles.powers_of(user(1)).unwrap().is_admin());
    let member = holding(initial(), &[MEMBER]);
    assert_eq!(rights(&member), [ServerRight::SeeMembers]);
    assert!(!member.powers_of(user(1)).unwrap().is_admin());
}

/// F593: whoever has no other role is a visitor, a newcomer included, even if
/// the line of a role never given were there.
#[test]
fn whoever_has_no_other_role_is_a_visitor() {
    for given in [&[][..], &[VISITOR], &[EVERYONE]] {
        let roles = holding(initial(), given);
        assert!(roles.is_visitor(user(1)), "{given:?}");
        assert_eq!(rights(&roles), [], "{given:?}");
        let standing = roles.standing_of(user(1)).unwrap();
        assert_eq!(standing.roles.as_slice(), [id(VISITOR)], "{given:?}");
    }
    let member = holding(initial(), &[MEMBER, VISITOR]);
    assert!(!member.is_visitor(user(1)));
    assert!(!member.holds(user(1), id(VISITOR)));
    assert!(member.holds(user(1), id(EVERYONE)));
    assert!(!member.is_visitor(user(2)), "unknown");
}

/// Without the built-in roles, or with a parent that is missing, nothing is
/// given: never a right by default.
#[test]
fn what_is_missing_gives_nothing() {
    let lost = holding(vec![custom(5, 99, &[])], &[5, 42]);
    assert_eq!(rights(&lost), []);
    let powers = lost.powers_of(user(1)).unwrap();
    let open = open_layout(vec![channel(1, ChannelType::Text, OwnSettings::default())]);
    let channels = Channels::new(open, &lost);
    let view = channels.policy(ChannelId::new(1).unwrap()).unwrap();
    assert!(!decide(powers, view.action(ChannelAction::View)).is_allowed());
    assert!(!powers.admins_only().is_allowed());
    assert!(Roles::default().powers_of(user(1)).is_none());
    assert!(!lost.gives(id(42), ServerRight::SeeMembers));
}

/// F592: a loop, which the writes refuse, is not followed for ever.
#[test]
fn a_loop_of_parents_ends() {
    let list = vec![
        custom(5, 6, &[]),
        custom(6, 5, &[ServerRight::ManageGifs]),
        custom(7, 5, &[]),
    ];
    assert!(descends_from(&list, id(5), id(6)));
    assert!(descends_from(&list, id(6), id(5)));
    assert!(!descends_from(&list, id(5), id(7)));
}

/// F594: everyone reads the roles of the others, the highest first, and what
/// protects them, a right that comes from a parent included.
#[test]
fn a_standing_says_the_roles_and_what_protects() {
    let list = with_built_in(vec![
        custom(5, 6, &[]),
        custom(6, EVERYONE, &[ServerRight::GiveRoles]),
        custom(7, EVERYONE, &[ServerRight::ManageMembers]),
    ]);
    let standing = holding(list.clone(), &[7, 5]).standing_of(user(1)).unwrap();
    assert_eq!(standing.roles.as_slice(), [id(5), id(7)]);
    assert!(!standing.has(Protection::Admin));
    assert!(standing.has(Protection::ManageMembers) && standing.has(Protection::GiveRoles));
    let admin = holding(list, &[ADMIN]).standing_of(user(1)).unwrap();
    assert!(admin.has(Protection::Admin));
}

/// The rights and the parents go to the admins alone; the others read their
/// own rights and the roles they may give (F594).
#[test]
fn only_an_admin_reads_the_settings_of_the_roles() {
    let list = with_built_in(vec![
        custom(5, EVERYONE, &[ServerRight::ManageGifs]),
        custom(6, EVERYONE, &[ServerRight::GiveRoles]),
        custom(7, 6, &[]),
    ]);
    let view = |given: &[u64]| holding(list.clone(), given).view_for(user(1)).unwrap();
    assert!(
        matches!(view(&[ADMIN]).access, Access::Admin { settings } if settings.as_slice().len() == 6)
    );
    let Access::Member { rights, may_give } = view(&[7]).access else {
        panic!("not an admin");
    };
    assert_eq!(rights.as_slice(), [ServerRight::GiveRoles]);
    assert_eq!(may_give.as_slice(), [id(6), id(7)]);
    let Access::Member { rights, may_give } = view(&[5]).access else {
        panic!("not an admin");
    };
    assert_eq!(rights.as_slice(), [ServerRight::ManageGifs]);
    assert_eq!(may_give, RoleIds::default());
    assert_eq!(view(&[]).list.as_slice().len(), 6);
}

/// Only the members whose roles or protections changed, and whom the others
/// knew.
#[test]
fn a_change_names_those_it_touches() {
    let gives = |rights: &[ServerRight]| with_built_in(vec![custom(5, EVERYONE, rights)]);
    let given = [(user(1), Some(id(5))), (user(2), None)];
    let before = Roles::new(gives(&[]), given);
    assert_eq!(Roles::new(gives(&[]), given).moved_since(&before), []);
    let silent = Roles::new(gives(&[ServerRight::ManageGifs]), given);
    assert_eq!(silent.moved_since(&before), []);
    let protects = Roles::new(gives(&[ServerRight::GiveRoles]), given);
    assert_eq!(protects.moved_since(&before), [user(1)]);
    // Nothing of their standing changes, but everyone now knows them (F602).
    let moderates = Roles::new(gives(&[ServerRight::ModerateVoice]), given);
    assert_eq!(moderates.standing_of(user(1)), before.standing_of(user(1)));
    assert_eq!(moderates.moved_since(&before), [user(1)]);
    let newcomer = given.into_iter().chain([(user(3), None)]);
    assert_eq!(Roles::new(gives(&[]), newcomer).moved_since(&before), []);
}
