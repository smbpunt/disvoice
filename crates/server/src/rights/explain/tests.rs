//! « See as » (F610): each reason, at each level, and never another answer than
//! what the channel tells the one it is about.

use std::sync::Arc;

use disvoice_protocol::{
    CategoryId, CategoryName, ChannelType, FeatureState, Position, RoleId, RoleIds, UserId,
};

use super::*;
use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures::{channel, lists, open, reserved};
use crate::rights::fixtures::{ADMIN, EVERYONE, MEMBER, VISITOR, custom, id, initial};
use crate::rights::layout::actions_of;
use crate::rights::{Channels, HistoryFloor};
use crate::server_info::{Layout, StoredCategory};

use ChannelAction::{
    Control, Launch, MentionEveryone, SendFiles, Share, Speak, View, Webcam, Write,
};

/// A role under that of the members, and one that nobody has above it.
const RAID: u64 = 10;
const LONELY: u64 = 11;

/// 1: an admin; 2: a visitor; 3: a raider; 4: a member who is a raider too.
fn roles() -> Roles {
    let mut list = initial();
    list.insert(1, custom(RAID, MEMBER, &[]));
    list.insert(2, custom(LONELY, EVERYONE, &[]));
    let user = |user| UserId::new(user).unwrap();
    let given = [
        (1, Some(ADMIN)),
        (2, None),
        (3, Some(RAID)),
        (4, Some(RAID)),
        (4, Some(MEMBER)),
    ];
    Roles::new(
        list,
        given.map(|(holder, role)| (user(holder), role.map(id))),
    )
}

const CATEGORY: u64 = 7;

/// Voice channel 1, alone; 2, in a category for the members that shares for
/// the raiders; 3, for the admins; text channel 4.
fn stored(playback: FeatureState) -> StoredRights {
    let category = StoredCategory {
        id: CategoryId::new(CATEGORY).unwrap(),
        name: CategoryName::new("catégorie").unwrap(),
        position: Position(0),
        own: lists(&[(View, &[MEMBER]), (Share, &[RAID])]),
    };
    let voice = |id, own| channel(id, ChannelType::Voice, own);
    let mut inside = voice(2, lists(&[(Webcam, &[LONELY, RAID])]));
    inside.category_id = Some(category.id);
    let layout = Layout {
        defaults: open(),
        categories: vec![category],
        channels: vec![
            voice(1, OwnSettings::default()),
            inside,
            voice(3, reserved()),
            channel(4, ChannelType::Text, OwnSettings::default()),
        ],
    };
    let roles = Arc::new(roles());
    let channels = Arc::new(Channels::new(layout, &roles));
    StoredRights {
        roles,
        channels,
        playback,
    }
}

fn chan(channel: u64) -> ChannelId {
    ChannelId::new(channel).unwrap()
}

fn of_channel(channel: u64) -> SettingsScope {
    SettingsScope::Channel {
        channel_id: chan(channel),
    }
}

fn of_category() -> SettingsScope {
    SettingsScope::Category {
        category_id: CategoryId::new(CATEGORY).unwrap(),
    }
}

fn viewer(stored: &StoredRights, user: u64) -> Viewer {
    let powers = stored.roles.powers_of(UserId::new(user).unwrap()).unwrap();
    Viewer::new(powers, HistoryFloor::default())
}

/// What is answered about each action.
fn answers(stored: &StoredRights, viewer: Viewer, channel: u64) -> ExplainedActions {
    explain(stored, viewer, chan(channel)).unwrap()
}

fn answer(all: &ExplainedActions, action: ChannelAction) -> AccessAnswer {
    let mut all = all.as_slice().iter();
    let found = all.find(|explained| explained.action == action);
    found.unwrap().answer.clone()
}

fn by(role: u64, from: SettingsScope) -> AccessAnswer {
    let role_id = id(role);
    AccessAnswer::Yes(AccessGrant::Role { role_id, from })
}

fn only(roles: &[u64]) -> RoleIds {
    RoleIds::new(roles.iter().copied().map(id).collect()).unwrap()
}

fn lacks(roles: &[u64], from: SettingsScope) -> AccessAnswer {
    let roles = only(roles);
    AccessAnswer::No(AccessLack::Roles { roles, from })
}

fn hidden(roles: &[u64], from: SettingsScope) -> AccessAnswer {
    let roles = only(roles);
    AccessAnswer::No(AccessLack::Hidden { roles, from })
}

/// F610: the role that gives the action and the level of its list; or the roles
/// that the list names, without those that come with them; or that the channel
/// is not seen, whatever the action's own list says.
#[test]
fn each_answer_names_the_list_that_decides() {
    let stored = stored(FeatureState::Enabled);
    let server = SettingsScope::Server;
    let raider = answers(&stored, viewer(&stored, 3), 2);
    for (action, expected) in [
        (View, by(RAID, of_category())),
        (Share, by(RAID, of_category())),
        (Webcam, by(RAID, of_channel(2))),
        (MentionEveryone, lacks(&[], server)),
        (Control, lacks(&[], server)),
    ] {
        assert_eq!(answer(&raider, action), expected, "{action:?}");
    }
    let everywhere = answers(&stored, viewer(&stored, 2), 1);
    assert_eq!(answer(&everywhere, Write), by(EVERYONE, server));

    // By their role alone: a member who is no raider.
    let member = stored.roles.powers_of_role(id(MEMBER)).unwrap();
    let member = Viewer::new(member, HistoryFloor::default());
    let member = answers(&stored, member, 2);
    assert_eq!(answer(&member, View), by(MEMBER, of_category()));
    assert_eq!(answer(&member, Share), lacks(&[RAID], of_category()));
    let webcam = lacks(&[RAID, LONELY], of_channel(2));
    assert_eq!(answer(&member, Webcam), webcam);

    let visitor = answers(&stored, viewer(&stored, 2), 2);
    assert_eq!(answer(&visitor, View), lacks(&[MEMBER], of_category()));
    for action in [Write, Speak, Share, Launch] {
        let expected = hidden(&[MEMBER], of_category());
        assert_eq!(answer(&visitor, action), expected, "{action:?}");
    }
    let closed = answers(&stored, viewer(&stored, 4), 3);
    assert_eq!(answer(&closed, View), lacks(&[], of_channel(3)));
    assert_eq!(answer(&closed, SendFiles), hidden(&[], of_channel(3)));
}

/// An admin does everything for that reason; a text channel has no action of a
/// voice one; an unknown channel has none.
#[test]
fn an_admin_is_stopped_by_no_list() {
    let stored = stored(FeatureState::Enabled);
    let admin = viewer(&stored, 1);
    for channel in 1..=4 {
        let all = answers(&stored, admin, channel);
        let given = AccessAnswer::Yes(AccessGrant::Admin);
        assert!(all.as_slice().iter().all(|one| one.answer == given));
    }
    let text = answers(&stored, admin, 4);
    let text = text.as_slice().iter().map(|one| one.action);
    let existing = ChannelAction::ALL.into_iter();
    let existing = existing.filter(|action| action.exists_in(ChannelType::Text));
    assert!(text.eq(existing));
    let unknown = explain(&stored, admin, chan(9));
    assert_eq!(unknown, Err(NotExplained::NotFound));
}

/// F542: switched off for the server, nobody launches nor controls, admins
/// included; whoever does not see the channel is told that first.
#[test]
fn what_is_switched_off_is_said() {
    let stored = stored(FeatureState::Disabled);
    let off = AccessAnswer::No(AccessLack::SwitchedOff);
    for user in [1, 3] {
        let all = answers(&stored, viewer(&stored, user), 2);
        for action in [Launch, Control] {
            assert_eq!(answer(&all, action), off, "{action:?} of {user}");
        }
        assert!(matches!(answer(&all, Share), AccessAnswer::Yes(_)));
    }
    let visitor = answers(&stored, viewer(&stored, 2), 2);
    let expected = hidden(&[MEMBER], of_category());
    assert_eq!(answer(&visitor, Launch), expected);
}

/// F110, X198: moved to a voice that they do not see, they speak there for that
/// reason, and do the rest as their roles say, except its chat.
#[test]
fn a_guest_speaks_because_they_were_moved() {
    let stored = stored(FeatureState::Enabled);
    let mut guest = viewer(&stored, 2);
    guest.guest = Some(chan(3));
    let all = answers(&stored, guest, 3);
    let moved = AccessAnswer::Yes(AccessGrant::Moved);
    assert_eq!(answer(&all, Speak), moved);
    assert_eq!(answer(&all, Share), by(EVERYONE, SettingsScope::Server));
    assert_eq!(answer(&all, View), lacks(&[], of_channel(3)));
    assert_eq!(answer(&all, Write), hidden(&[], of_channel(3)));
    // Nowhere else.
    let elsewhere = answers(&stored, guest, 2);
    let expected = hidden(&[MEMBER], of_category());
    assert_eq!(answer(&elsewhere, Speak), expected);
}

/// F604, F610: what is explained as allowed is what the channel tells, for each
/// user, seated as a guest or not, in each channel.
#[test]
fn what_is_explained_is_what_is_told() {
    let stored = stored(FeatureState::Enabled);
    for user in 1..=4 {
        for guest in [None, Some(chan(2)), Some(chan(3))] {
            let mut viewer = viewer(&stored, user);
            viewer.guest = guest;
            for (channel, rules) in stored.channels.iter() {
                let all = explain(&stored, viewer, channel.id).unwrap();
                let yes = all
                    .as_slice()
                    .iter()
                    .filter(|one| matches!(one.answer, AccessAnswer::Yes(_)));
                let yes: Vec<_> = yes.map(|one| one.action).collect();
                let told: Vec<_> = actions_of(viewer, channel.id, rules).iter().collect();
                assert_eq!(yes, told, "{user} in {}", channel.id);
            }
        }
    }
    let unknown: Option<RoleId> = RoleId::new(99).ok();
    assert!(stored.roles.powers_of_role(unknown.unwrap()).is_none());
    assert!(stored.roles.powers_of_role(id(VISITOR)).is_some());
}
