//! The settings as they are stored, and as the admins read them (F604, F611).

use disvoice_protocol::{
    CategoryId, CategoryName, ChannelId, ChannelType, Position, ScopeSettings, Setting,
    SettingExceptions, SettingState, SettingsScope,
};

use super::fixtures::{
    OPEN_DEFAULTS, STARTING_DEFAULTS, channel, every_own, list, lists, open, starting,
};
use super::view::{UnknownScope, settings_of};
use super::*;
use crate::rights::fixtures::{EVERYONE, MEMBER, id};
use crate::server_info::{Layout, StoredCategory, StoredChannel};

fn of_category(id: u64) -> SettingsScope {
    let category_id = CategoryId::new(id).unwrap();
    SettingsScope::Category { category_id }
}

fn of_channel(id: u64) -> SettingsScope {
    let channel_id = ChannelId::new(id).unwrap();
    SettingsScope::Channel { channel_id }
}

/// Category 1, with these settings, holds channel 1, a voice with these
/// others, and channel 2, a text that follows; channel 3, a voice, is outside.
fn layout(category: OwnSettings, own: OwnSettings) -> Layout {
    let category_id = CategoryId::new(1).ok();
    let inside = |id, channel_type, own| StoredChannel {
        category_id,
        ..channel(id, channel_type, own)
    };
    Layout {
        defaults: starting(),
        categories: vec![StoredCategory {
            id: CategoryId::new(1).unwrap(),
            name: CategoryName::new("cat").unwrap(),
            position: Position(0),
            own: category,
        }],
        channels: vec![
            inside(1, ChannelType::Voice, own),
            inside(2, ChannelType::Text, OwnSettings::default()),
            channel(3, ChannelType::Voice, OwnSettings::default()),
        ],
    }
}

/// F611: an empty list of its own is not the absence of one.
#[test]
fn an_empty_list_does_not_follow() {
    let (everyone, nobody) = (list(&[EVERYONE]), list(&[]));
    let own = Inherited::Own(nobody.clone());
    assert_ne!(own, Inherited::Follow);
    let follow = Inherited::Follow;
    assert_eq!(
        resolve(&everyone, None, Some(&own)),
        (&nobody, Level::Channel)
    );
    assert_eq!(
        resolve(&everyone, Some(&own), Some(&follow)),
        (&nobody, Level::Category)
    );
    assert_eq!(
        resolve(&everyone, Some(&follow), Some(&follow)),
        (&everyone, Level::Server)
    );
    let mut settings = lists(&[(ChannelAction::View, &[])]);
    let view = SettingKey::Allowed {
        action: ChannelAction::View,
    };
    assert!(settings.has(view));
    assert_eq!(settings.count(), 1);
    settings.reset(view);
    assert_eq!(settings, OwnSettings::default());
}

/// A list is the same whatever the order of its roles, each said once.
#[test]
fn a_list_has_no_order() {
    let roles = |ids: &[u64]| RoleIds::new(ids.iter().copied().map(id).collect()).unwrap();
    assert_eq!(RoleList::from(roles(&[4, 3])), list(&[3, 4]));
    assert_eq!(list(&[4, 3, 4]).ids(), [id(3), id(4)]);
}

/// Each setting is found, counted and given back, alone.
#[test]
fn each_setting_follows_again_alone() {
    let every = every_own(&[]);
    assert_eq!(every.count(), 15);
    for key in SettingKey::all() {
        let mut own = every.clone();
        own.reset(key);
        assert!(!own.has(key), "{key:?}");
        assert_eq!(own.count(), 14, "{key:?}");
    }
}

/// The sections that the tests write in a configuration file say what the
/// settings of the tests say.
#[test]
fn the_sections_of_the_tests_are_their_settings() {
    for (section, expected) in [(OPEN_DEFAULTS, open()), (STARTING_DEFAULTS, starting())] {
        let text = format!(
            "config_version = 3\nname = \"S\"\nmax_users = 10\nadmins = []\n[network]\n\
             bind_address = \"127.0.0.1\"\nwebsocket_port = 1\naudio_port = 2\n{section}"
        );
        let file = crate::config::parse(&text).unwrap();
        let roles = crate::rights::fixtures::initial();
        let known = |name: &disvoice_protocol::RoleName| {
            let role = roles.iter().find(|role| role.name == *name);
            role.unwrap().id
        };
        let read = file.defaults().with_lists(|names| {
            let ids = names.as_slice().iter().map(known);
            RoleList::new(ids)
        });
        assert_eq!(read.unwrap(), expected);
    }
}

fn bitrate(settings: &ScopeSettings) -> &Setting<Bitrate> {
    settings.bitrate.as_ref().unwrap()
}

fn kbps(value: u32) -> Bitrate {
    Bitrate::from_kbps(value).unwrap()
}

/// F611: what each scope reads: its value, its own or not, and what it would
/// follow, with where that one is set.
#[test]
fn a_scope_says_its_value_and_what_it_follows() {
    let with = |value| OwnSettings {
        bitrate: Inherited::Own(kbps(value)),
        ..OwnSettings::default()
    };
    let layout = layout(with(96), with(128));
    let state = |scope| bitrate(&settings_of(&layout, scope).unwrap()).state.clone();
    let followed = |value, from| disvoice_protocol::Followed {
        value: kbps(value),
        from,
    };
    assert_eq!(
        state(SettingsScope::Server),
        SettingState::Own {
            value: kbps(64),
            above: None
        }
    );
    assert_eq!(
        state(of_category(1)),
        SettingState::Own {
            value: kbps(96),
            above: Some(followed(64, SettingsScope::Server))
        }
    );
    assert_eq!(
        state(of_channel(1)),
        SettingState::Own {
            value: kbps(128),
            above: Some(followed(96, of_category(1)))
        }
    );
    assert_eq!(
        state(of_channel(3)),
        SettingState::Followed(followed(64, SettingsScope::Server))
    );
    let text = settings_of(&layout, of_channel(2)).unwrap();
    assert_eq!(text.bitrate, None, "no voice there");
    assert_eq!(text.allowed.as_slice().len(), 5);
    assert_eq!(
        text.history.state,
        SettingState::Followed(disvoice_protocol::Followed {
            value: HistoryMode::SinceJoin,
            from: SettingsScope::Server,
        }),
        "the category follows too: the value is that of the server"
    );
}

/// F611: an empty list is told as its own, and the roles of the one it would
/// follow are told too.
#[test]
fn an_empty_list_is_told_as_its_own() {
    let layout = layout(
        lists(&[(ChannelAction::Write, &[EVERYONE])]),
        lists(&[(ChannelAction::Write, &[])]),
    );
    let read = settings_of(&layout, of_channel(1)).unwrap();
    let mut lists = read.allowed.as_slice().iter();
    let write = lists
        .find(|one| one.action == ChannelAction::Write)
        .unwrap();
    let SettingState::Own { value, above } = &write.roles.state else {
        panic!("its own expected: {write:?}");
    };
    assert!(value.as_slice().is_empty());
    let above = above.as_ref().unwrap();
    assert_eq!(above.value.as_slice(), [id(EVERYONE)]);
    assert_eq!(above.from, of_category(1));
}

/// F611: which channels under a scope do not follow it: named when alone,
/// counted otherwise; a text channel has nothing to follow of the voice, and
/// those of a category that has its own do not follow the server.
#[test]
fn the_exceptions_under_a_scope_are_counted() {
    let speak = |roles: &[u64]| lists(&[(ChannelAction::Speak, roles)]);
    let view = |roles: &[u64]| lists(&[(ChannelAction::View, roles)]);
    let exceptions = |layout: &Layout, scope, action| {
        let read = settings_of(layout, scope).unwrap();
        let mut lists = read.allowed.as_slice().iter();
        let list = lists.find(|one| one.action == action).unwrap();
        list.roles.exceptions
    };
    let one = |id| SettingExceptions::One {
        channel_id: ChannelId::new(id).unwrap(),
    };
    let (server, category) = (SettingsScope::Server, of_category(1));
    let (view_of, speak_of) = (ChannelAction::View, ChannelAction::Speak);

    let alone = layout(OwnSettings::default(), view(&[MEMBER]));
    assert_eq!(exceptions(&alone, server, view_of), one(1));
    assert_eq!(exceptions(&alone, category, view_of), one(1));
    assert_eq!(
        exceptions(&alone, of_channel(1), view_of),
        SettingExceptions::None
    );
    let between = layout(view(&[]), OwnSettings::default());
    let two = SettingExceptions::Several { count: 2 };
    assert_eq!(exceptions(&between, server, view_of), two);
    assert_eq!(
        exceptions(&between, category, view_of),
        SettingExceptions::None
    );
    let voices = layout(speak(&[]), OwnSettings::default());
    assert_eq!(exceptions(&voices, server, speak_of), one(1));
}

/// Settings of a category or of a channel that is not there.
#[test]
fn an_unknown_scope_is_not_read() {
    let layout = layout(OwnSettings::default(), OwnSettings::default());
    for scope in [of_category(2), of_channel(9)] {
        assert_eq!(settings_of(&layout, scope), Err(UnknownScope::NotFound));
    }
}

/// Fifty roles in every list of a channel, of its category and of the server:
/// what a scope sends stays under 32 KiB.
#[test]
fn the_largest_settings_fit() {
    let roles: Vec<u64> = (1..=50).map(|role| u64::MAX / 2 - role).collect();
    let mut layout = layout(every_own(&roles), every_own(&roles));
    layout.defaults.allowed = PerAction::new(|_| list(&roles));
    for scope in [SettingsScope::Server, of_category(1), of_channel(1)] {
        let settings = Box::new(settings_of(&layout, scope).unwrap());
        let event = disvoice_protocol::SettingsEvent::Settings { scope, settings };
        let message = disvoice_protocol::ServerMessage::Settings(event);
        let size = serde_json::to_vec(&message).unwrap().len();
        println!("{scope:?}: {size} bytes");
        assert!(size < 32 * 1024, "{scope:?}: {size}");
    }
}
