//! What applies to a channel, from the three levels (F604, F611).

use disvoice_protocol::{CategoryName, Position, ServerRight};

use super::*;
use crate::channel_settings::fixtures::{
    channel, every_own, list, lists, open, open_layout, starting,
};
use crate::rights::fixtures::{
    EVERYONE, MEMBER, Rank, custom, id, initial, one_per_right, powers, roles_of,
};
use crate::rights::{Decision, Role, Why, WhyNot, decide};
use crate::server_info::StoredCategory;

const VOICE: ChannelType = ChannelType::Voice;

/// Category 1, with these settings, which holds channel 1, with these others;
/// channel 2 is outside.
fn nested(category: OwnSettings, own: OwnSettings) -> Layout {
    let category_id = CategoryId::new(1).unwrap();
    let inside = StoredChannel {
        category_id: Some(category_id),
        ..channel(1, VOICE, own)
    };
    Layout {
        defaults: starting(),
        categories: vec![StoredCategory {
            id: category_id,
            name: CategoryName::new("cat").unwrap(),
            position: Position(0),
            own: category,
        }],
        channels: vec![channel(2, VOICE, OwnSettings::default()), inside],
    }
}

fn applied(layout: Layout) -> Channels {
    Channels::new(layout, &roles_of(&[]))
}

fn rules(channels: &Channels, channel: u64) -> &ChannelRules {
    channels.rules(ChannelId::new(channel).unwrap()).unwrap()
}

/// F604: each role, for each action, where the action is for everyone, for the
/// members, for one role and for the admins alone; the list of an action says
/// nothing of another.
#[test]
fn each_action_is_for_the_roles_of_its_list() {
    let gifs = ServerRight::ManageGifs;
    let named = Rank::With(gifs);
    let role = named.role().unwrap().get();
    let ranks = [Rank::Visitor, Rank::Member, named, Rank::Admin];
    for action in ChannelAction::ALL {
        for (roles, expected) in [
            (&[EVERYONE][..], [true, true, true, true]),
            (&[MEMBER], [false, true, false, true]),
            (&[role], [false, false, true, true]),
            (&[MEMBER, role], [false, true, true, true]),
            (&[], [false, false, false, true]),
        ] {
            let mut all = [&[][..]; 10];
            all[action as usize] = roles;
            let own: Vec<_> = ChannelAction::ALL.into_iter().zip(all).collect();
            let channels = applied(open_layout(vec![channel(1, VOICE, lists(&own))]));
            let policy = rules(&channels, 1).policy;
            let may = |rank, action| decide(powers(rank), policy.action(action)).is_allowed();
            assert_eq!(ranks.map(|rank| may(rank, action)), expected, "{action:?}");
            let others = ChannelAction::ALL.into_iter().filter(|one| *one != action);
            for other in others {
                assert!(!may(Rank::Member, other), "{other:?} by {action:?}");
            }
        }
    }
}

/// F611: each list, set at each level; the most precise one counts alone, the
/// others add nothing. Empty, it does not follow: for the admins alone.
#[test]
fn the_most_precise_list_counts() {
    for action in ChannelAction::ALL {
        for (own, expected) in [
            (&[MEMBER][..], Decision::Allowed(why(Level::Channel))),
            (&[], refused(action, Level::Channel)),
        ] {
            let everyone = lists(&[(action, &[EVERYONE])]);
            let channels = applied(nested(everyone, lists(&[(action, own)])));
            let inside = rules(&channels, 1).policy.action(action);
            assert_eq!(decide(powers(Rank::Member), inside), expected);
            assert!(!decide(powers(Rank::Visitor), inside).is_allowed());
            assert!(decide(powers(Rank::Admin), inside).is_allowed());
        }
        let category = lists(&[(action, &[])]);
        let channels = applied(nested(category, OwnSettings::default()));
        let [inside, outside] = [1, 2].map(|id| rules(&channels, id).policy.action(action));
        let member = powers(Rank::Member);
        assert_eq!(decide(member, inside), refused(action, Level::Category));
        let closed = matches!(
            action,
            ChannelAction::MentionEveryone | ChannelAction::Control
        );
        let expected = if closed {
            refused(action, Level::Server)
        } else {
            Decision::Allowed(why(Level::Server))
        };
        assert_eq!(decide(member, outside), expected);
    }
}

/// Allowed by the list of this level, thanks to the second role of the server.
fn why(level: Level) -> Why {
    Why::Listed { rank: 1, level }
}

fn refused(action: ChannelAction, level: Level) -> Decision {
    Decision::Denied(WhyNot::NotListed { action, level })
}

/// F611: the other settings, at each level.
#[test]
fn the_most_precise_value_counts() {
    let server = applied(nested(OwnSettings::default(), OwnSettings::default()));
    let category = applied(nested(every_own(&[]), OwnSettings::default()));
    let mut own = OwnSettings {
        history: Inherited::Own(HistoryMode::SinceJoin),
        ..OwnSettings::default()
    };
    own.bitrate = Inherited::Own(Bitrate::from_kbps(32).unwrap());
    let both = applied(nested(every_own(&[]), own));
    let values = |channels: &Channels, id| {
        let rules = rules(channels, id);
        let kept = (rules.keep_files, rules.keep_messages);
        let bitrate = rules.bitrate.kbps();
        (rules.policy.history, rules.formatting, kept, bitrate)
    };
    let defaults = (
        HistoryMode::SinceJoin,
        ChannelFormatting::Enabled,
        (Retention::Forever, Retention::Forever),
        64,
    );
    let (disabled, kept) = (
        ChannelFormatting::Disabled,
        (Retention::Days7, Retention::Days365),
    );
    assert_eq!(values(&server, 1), defaults);
    let of_category = (HistoryMode::Full, disabled, kept, 128);
    assert_eq!(values(&category, 1), of_category);
    assert_eq!(values(&category, 2), defaults, "outside the category");
    let mixed = (HistoryMode::SinceJoin, disabled, kept, 32);
    assert_eq!(values(&both, 1), mixed);
}

/// F604: naming a role names its descendants, and never its ancestors.
#[test]
fn a_list_holds_the_descendants() {
    let (parent, child, other) = (20, 21, 22);
    let mut roles = initial();
    let added = [(parent, EVERYONE), (child, parent), (other, EVERYONE)];
    let added: Vec<Role> = added.map(|(role, above)| custom(role, above, &[])).into();
    roles.splice(1..1, added);
    let user = |n| disvoice_protocol::UserId::new(n).unwrap();
    let given = [parent, child, other].map(|role| (user(role), Some(id(role))));
    let roles = Roles::new(roles, given);
    let own = lists(&[
        (ChannelAction::View, &[parent]),
        (ChannelAction::Write, &[child]),
    ]);
    let channels = Channels::new(open_layout(vec![channel(1, VOICE, own)]), &roles);
    let policy = rules(&channels, 1).policy;
    let may = |action| {
        [parent, child, other].map(|role| {
            let powers = roles.powers_of(user(role)).unwrap();
            decide(powers, policy.action(action)).is_allowed()
        })
    };
    assert_eq!(may(ChannelAction::View), [true, true, false]);
    assert_eq!(may(ChannelAction::Write), [false, true, false]);
    // A role that is gone names nobody.
    assert_eq!(roles.covered(&list(&[99])), roles.covered(&list(&[])));
}

/// F249, X205: the library is fed by what everyone sees, or all those who see
/// the channels of the server; where that is only the admins, by what everyone
/// sees alone.
#[test]
fn the_library_is_fed_by_what_all_see() {
    let fed = |defaults: &[u64], own: OwnSettings| {
        let mut layout = open_layout(vec![channel(1, VOICE, own)]);
        *layout.defaults.allowed.get_mut(ChannelAction::View) = list(defaults);
        rules(&applied(layout), 1).policy.library == Library::Fed
    };
    let view = |roles: &[u64]| lists(&[(ChannelAction::View, roles)]);
    for (defaults, expected) in [
        (&[EVERYONE][..], [true, true, false, false]),
        (&[MEMBER], [true, true, true, false]),
        (&[], [false, true, false, false]),
    ] {
        let own = [
            OwnSettings::default(),
            view(&[EVERYONE]),
            view(&[MEMBER]),
            view(&[]),
        ];
        assert_eq!(own.map(|own| fed(defaults, own)), expected, "{defaults:?}");
    }
}

/// F599, X212: a channel is opened as soon as a role that did not see it does,
/// whether someone has that role or not; a created channel is not opened.
#[test]
fn a_channel_is_opened_to_a_role_without_holder() {
    let roles = Roles::new(one_per_right(), []);
    let seen_by = |lists_of: &[(u64, &[u64])]| {
        let channels = lists_of.iter().map(|(id, roles)| {
            let own = lists(&[(ChannelAction::View, roles)]);
            channel(*id, VOICE, own)
        });
        Channels::new(open_layout(channels.collect()), &roles)
    };
    let opened = |before: &[u64], after: &[u64]| {
        let (before, after) = (seen_by(&[(1, before)]), seen_by(&[(1, after)]));
        after.opened_since(&before).count()
    };
    assert_eq!(opened(&[], &[10]), 1);
    assert_eq!(opened(&[10], &[11]), 1, "one for another");
    assert_eq!(opened(&[10, 11], &[10]), 0);
    assert_eq!(opened(&[EVERYONE], &[MEMBER]), 0);
    assert_eq!(opened(&[MEMBER], &[EVERYONE]), 1);
    let (before, after) = (seen_by(&[(1, &[])]), seen_by(&[(1, &[]), (2, &[EVERYONE])]));
    assert_eq!(after.opened_since(&before).count(), 0);
}

/// Who would see what is put in a category, which may hold nothing (X211).
#[test]
fn a_category_says_who_would_see_what_it_holds() {
    let view = |own| {
        let channels = applied(nested(own, OwnSettings::default()));
        let action = channels.view_in(CategoryId::new(1).unwrap()).unwrap();
        [Rank::Visitor, Rank::Member, Rank::Admin]
            .map(|rank| decide(powers(rank), action).is_allowed())
    };
    assert_eq!(view(OwnSettings::default()), [false, true, true]);
    let of = |roles| lists(&[(ChannelAction::View, roles)]);
    assert_eq!(view(of(&[EVERYONE])), [true, true, true]);
    assert_eq!(view(of(&[])), [false, false, true]);
    let none = applied(nested(OwnSettings::default(), OwnSettings::default()));
    assert!(none.view_in(CategoryId::new(9).unwrap()).is_none());
}

/// The admins, whom no list names, are in all of them, and the lists of a
/// server that could not be read name nobody else.
#[test]
fn the_admins_do_everything() {
    for defaults in [Default::default(), starting(), open()] {
        let layout = Layout {
            defaults,
            ..nested(OwnSettings::default(), every_own(&[]))
        };
        let channels = applied(layout);
        for action in ChannelAction::ALL {
            let policy = rules(&channels, 1).policy;
            let decision = decide(powers(Rank::Admin), policy.action(action));
            let Decision::Allowed(Why::Listed { rank, .. }) = decision else {
                panic!("{action:?}: {decision:?}");
            };
            assert_eq!(rank, 0);
        }
    }
}
