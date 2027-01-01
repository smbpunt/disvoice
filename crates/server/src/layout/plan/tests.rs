use super::*;
use crate::channel_settings::fixtures::{every_own, lists, starting};
use crate::channel_settings::{Inherited, OwnSettings};
use disvoice_protocol::{
    Bitrate, ChannelAction, ErrorCode, HistoryMode, RoleIds, SettingKey, SettingValue,
    SettingsScope,
};

fn category(id: u64, position: u32) -> StoredCategory {
    StoredCategory {
        id: CategoryId::new(id).unwrap(),
        name: CategoryName::new(format!("cat{id}")).unwrap(),
        position: Position(position),
        own: OwnSettings::default(),
    }
}

fn channel(id: u64, category: Option<u64>, position: u32) -> StoredChannel {
    StoredChannel {
        id: ChannelId::new(id).unwrap(),
        category_id: category.map(|id| CategoryId::new(id).unwrap()),
        name: ChannelName::new(format!("chan{id}")).unwrap(),
        channel_type: ChannelType::Text,
        position: Position(position),
        own: OwnSettings::default(),
    }
}

/// Outside any category: channel 1; category 1: channels 2, 3, 4; category 2: channel 5.
pub(super) fn layout() -> Layout {
    Layout {
        defaults: starting(),
        categories: vec![category(1, 0), category(2, 1)],
        channels: vec![
            channel(1, None, 0),
            channel(2, Some(1), 0),
            channel(3, Some(1), 1),
            channel(4, Some(1), 2),
            channel(5, Some(2), 0),
        ],
    }
}

pub(super) fn cat(id: u64) -> CategoryId {
    CategoryId::new(id).unwrap()
}

pub(super) fn chan(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn run(edit: LayoutEdit) -> Result<Vec<Step>, LayoutError> {
    plan(&layout(), edit)
}

#[test]
fn insert_at_clamps_to_the_end() {
    assert_eq!(insert_at(vec![1, 2], 9, Position(0)), [9, 1, 2]);
    assert_eq!(insert_at(vec![1, 2], 9, Position(1)), [1, 9, 2]);
    assert_eq!(insert_at(vec![1, 2], 9, Position(99)), [1, 2, 9]);
}

#[test]
fn new_category_and_channel_go_last() {
    let name = CategoryName::new("Nouvelle").unwrap();
    let steps = run(LayoutEdit::CreateCategory { name: name.clone() }).unwrap();
    let position = Position(2);
    assert_eq!(steps, [Step::InsertCategory { name, position }]);
    let name = ChannelName::new("vocal").unwrap();
    let edit = LayoutEdit::CreateChannel {
        category_id: Some(cat(1)),
        name: name.clone(),
        channel_type: ChannelType::Voice,
    };
    let expected = Step::InsertChannel {
        category_id: Some(cat(1)),
        name,
        channel_type: ChannelType::Voice,
        position: Position(3),
    };
    assert_eq!(run(edit).unwrap(), [expected]);
}

#[test]
fn unknown_ids_are_not_found() {
    let name = ChannelName::new("x").unwrap();
    let unknown_category = LayoutEdit::CreateChannel {
        category_id: Some(cat(9)),
        name: name.clone(),
        channel_type: ChannelType::Text,
    };
    assert_eq!(run(unknown_category), Err(LayoutError::NotFound));
    let unknown_channel = LayoutEdit::RenameChannel {
        channel_id: chan(9),
        name,
    };
    assert_eq!(run(unknown_channel), Err(LayoutError::NotFound));
    let delete = LayoutEdit::DeleteCategory {
        category_id: cat(9),
    };
    assert_eq!(run(delete), Err(LayoutError::NotFound));
}

#[test]
fn moving_a_category_shifts_the_others() {
    let edit = LayoutEdit::MoveCategory {
        category_id: cat(2),
        position: Position(0),
    };
    let expected = vec![category(2, 0), category(1, 1)];
    assert_eq!(run(edit).unwrap(), [Step::SaveCategories(expected)]);
}

#[test]
fn moving_a_channel_within_its_category() {
    let edit = LayoutEdit::MoveChannel {
        channel_id: chan(4),
        category_id: Some(cat(1)),
        position: Position(0),
    };
    let expected = vec![
        channel(4, Some(1), 0),
        channel(2, Some(1), 1),
        channel(3, Some(1), 2),
    ];
    assert_eq!(run(edit).unwrap(), [Step::SaveChannels(expected)]);
}

#[test]
fn moving_a_channel_to_another_category_closes_the_gap() {
    let edit = LayoutEdit::MoveChannel {
        channel_id: chan(2),
        category_id: Some(cat(2)),
        position: Position(50),
    };
    let expected = vec![
        channel(2, Some(2), 1),
        channel(3, Some(1), 0),
        channel(4, Some(1), 1),
    ];
    assert_eq!(run(edit).unwrap(), [Step::SaveChannels(expected)]);
}

#[test]
fn deleting_a_category_moves_its_channels_out() {
    let steps = run(LayoutEdit::DeleteCategory {
        category_id: cat(1),
    })
    .unwrap();
    let orphans = vec![
        channel(2, None, 1),
        channel(3, None, 2),
        channel(4, None, 3),
    ];
    assert_eq!(
        steps,
        [
            Step::SaveChannels(orphans),
            Step::DeleteCategory(cat(1)),
            Step::SaveCategories(vec![category(2, 0)]),
        ]
    );
}

#[test]
fn deleting_a_channel_renumbers_its_siblings() {
    let steps = run(LayoutEdit::DeleteChannel {
        channel_id: chan(2),
    })
    .unwrap();
    let renumbered = vec![channel(3, Some(1), 0), channel(4, Some(1), 1)];
    assert_eq!(
        steps,
        [Step::DeleteChannel(chan(2)), Step::SaveChannels(renumbered)]
    );
}

fn of_channel(id: u64) -> SettingsScope {
    SettingsScope::Channel {
        channel_id: chan(id),
    }
}

fn of_category(id: u64) -> SettingsScope {
    SettingsScope::Category {
        category_id: cat(id),
    }
}

/// A value of each setting, for the admins alone when it is a list.
fn values() -> Vec<SettingValue> {
    let own = every_own(&[]);
    let list = |action| SettingValue::Allowed {
        action,
        roles: RoleIds::default(),
    };
    let mut values: Vec<_> = ChannelAction::ALL.map(list).to_vec();
    values.extend([
        SettingValue::History {
            history: *own.history.own().unwrap(),
        },
        SettingValue::Formatting {
            formatting: *own.formatting.own().unwrap(),
        },
        SettingValue::KeepFiles {
            keep_files: *own.keep_files.own().unwrap(),
        },
        SettingValue::KeepMessages {
            keep_messages: *own.keep_messages.own().unwrap(),
        },
        SettingValue::Bitrate {
            bitrate: *own.bitrate.own().unwrap(),
        },
    ]);
    values
}

/// F611: each setting is set at each level, and only it; the text channels have
/// none of those of the voice.
#[test]
fn each_setting_is_set_at_each_level() {
    let keys: Vec<_> = values().iter().map(SettingValue::key).collect();
    assert_eq!(keys, SettingKey::all().collect::<Vec<_>>());
    for value in values() {
        let key = value.key();
        let mut own = OwnSettings::default();
        own.set(value.clone());
        assert!(SettingKey::all().all(|other| own.has(other) == (other == key)));
        let set = |scope| {
            run(LayoutEdit::SetSetting {
                scope,
                value: value.clone(),
            })
        };
        let mut server = starting();
        server.set(value.clone());
        assert_eq!(
            set(SettingsScope::Server),
            Ok(vec![Step::SaveDefaults(Box::new(server))])
        );
        let expected = StoredCategory {
            own: own.clone(),
            ..category(1, 0)
        };
        assert_eq!(
            set(of_category(1)),
            Ok(vec![Step::SaveCategories(vec![expected])])
        );
        let expected = StoredChannel {
            own,
            ..channel(1, None, 0)
        };
        let expected = if key.exists_in(ChannelType::Text) {
            Ok(vec![Step::SaveChannels(vec![expected])])
        } else {
            Err(LayoutError::NotVoice)
        };
        assert_eq!(set(of_channel(1)), expected, "{key:?}");
        assert_eq!(set(of_channel(9)), Err(LayoutError::NotFound));
        assert_eq!(set(of_category(9)), Err(LayoutError::NotFound));
    }
    assert_eq!(
        ErrorCode::from(LayoutError::NotVoice),
        ErrorCode::InvalidState
    );
}

/// F611: a setting given back follows again, and no other one does; all of them
/// at once too. Nothing is above the server.
#[test]
fn a_setting_or_all_of_them_follow_again() {
    let mut layout = layout();
    layout.categories[0].own = every_own(&[4]);
    layout.channels[1].own = every_own(&[]);
    layout.channels[1].channel_type = ChannelType::Voice;
    for key in SettingKey::all() {
        let reset = |scope| plan(&layout, LayoutEdit::ResetSetting { scope, key });
        let without = |mut own: OwnSettings| {
            own.reset(key);
            assert!(SettingKey::all().all(|other| own.has(other) != (other == key)));
            own
        };
        let expected = StoredChannel {
            own: without(every_own(&[])),
            ..layout.channels[1].clone()
        };
        assert_eq!(
            reset(of_channel(2)),
            Ok(vec![Step::SaveChannels(vec![expected])])
        );
        let expected = StoredCategory {
            own: without(every_own(&[4])),
            ..category(1, 0)
        };
        assert_eq!(
            reset(of_category(1)),
            Ok(vec![Step::SaveCategories(vec![expected])])
        );
        assert_eq!(reset(SettingsScope::Server), Err(LayoutError::NothingAbove));
    }
    let every = |scope| plan(&layout, LayoutEdit::ResetSettings { scope });
    let followed = StoredChannel {
        own: OwnSettings::default(),
        ..layout.channels[1].clone()
    };
    assert_eq!(
        every(of_channel(2)),
        Ok(vec![Step::SaveChannels(vec![followed])])
    );
    assert_eq!(
        every(of_category(1)),
        Ok(vec![Step::SaveCategories(vec![category(1, 0)])])
    );
    assert_eq!(every(SettingsScope::Server), Err(LayoutError::NothingAbove));
}

/// F613: a channel that moves, or whose category is deleted, keeps what it has
/// of its own and nothing else: the rest is not written, it follows.
#[test]
fn a_moved_channel_keeps_only_its_own_settings() {
    let mut layout = layout();
    layout.categories[0].own = every_own(&[4]);
    let own = OwnSettings {
        history: Inherited::Own(HistoryMode::Full),
        bitrate: Inherited::Own(Bitrate::DEFAULT),
        ..lists(&[(ChannelAction::View, &[])])
    };
    layout.channels[1].own = own.clone();
    let out = LayoutEdit::MoveChannel {
        channel_id: chan(2),
        category_id: None,
        position: Position(0),
    };
    let delete = LayoutEdit::DeleteCategory {
        category_id: cat(1),
    };
    for edit in [out, delete] {
        let steps = plan(&layout, edit).unwrap();
        let saved = steps.iter().find_map(|step| match step {
            Step::SaveChannels(channels) => Some(channels),
            _ => None,
        });
        let moved = saved.unwrap().iter().find(|saved| saved.id == chan(2));
        let moved = moved.unwrap();
        assert_eq!((moved.category_id, &moved.own), (None, &own));
        let other = saved.unwrap().iter().find(|saved| saved.id == chan(3));
        assert_eq!(other.unwrap().own, OwnSettings::default());
    }
}
