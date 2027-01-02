//! Settings of the channels (F604, F611): their JSON form, and the heaviest
//! frame of the settings of a scope.

use super::*;

fn server_scope() -> SettingsScope {
    SettingsScope::Server
}

fn category_scope() -> SettingsScope {
    SettingsScope::Category {
        category_id: CategoryId::new(2).unwrap(),
    }
}

fn channel_scope() -> SettingsScope {
    SettingsScope::Channel {
        channel_id: ChannelId::new(5).unwrap(),
    }
}

pub(super) fn role_ids(ids: &[u64]) -> RoleIds {
    RoleIds::new(ids.iter().copied().map(role).collect()).unwrap()
}

/// Checks the JSON of a request, whose every field is required.
pub(super) fn assert_settings_request(request: SettingsRequest, mut expected: Value) {
    let message = ClientMessage::Settings(request);
    let fields: Vec<String> = expected.as_object().unwrap().keys().cloned().collect();
    expected["request_id"] = json!(1);
    let sent = ClientFrame {
        request_id: RequestId(1),
        message: message.clone(),
    };
    assert_eq!(serde_json::to_value(&sent).unwrap(), expected);
    assert_eq!(read_client(expected.clone()).unwrap(), message);
    for field in fields {
        assert!(read_client(without(&expected, &field)).is_err(), "{field}");
    }
}

/// F604: ten actions, whose last five only exist in a voice channel.
#[test]
fn the_ten_actions_have_these_names_and_places() {
    let names = [
        "view",
        "write",
        "react",
        "send_files",
        "mention_everyone",
        "speak",
        "share",
        "webcam",
        "launch",
        "control",
    ];
    for (rank, (action, name)) in ChannelAction::ALL.into_iter().zip(names).enumerate() {
        assert_json(action, json!(name));
        assert!(action.exists_in(ChannelType::Voice));
        assert_eq!(action.exists_in(ChannelType::Text), rank < 5, "{name}");
        assert_json(ChannelActions::from_iter([action]), json!(1 << rank));
    }
    assert_json(ChannelActions::ALL, json!(1023));
    assert_json(ChannelActions::default(), json!(0));
    // The actions of a newer version are left out, never allowed (F622).
    let read = |bits: u64| serde_json::from_value::<ChannelActions>(json!(bits)).unwrap();
    assert_eq!(read(1024), ChannelActions::default());
    assert_eq!(read(u64::MAX), ChannelActions::ALL);
    for wrong in [json!(-1), json!(1.5), json!("view"), json!(null)] {
        assert!(serde_json::from_value::<ChannelActions>(wrong).is_err());
    }
    assert_eq!(ChannelActions::ALL.iter().count(), 10);
}

/// F611: fifteen settings; a text channel has neither the vocal lists nor a
/// bitrate.
#[test]
fn a_text_channel_has_nine_of_the_fifteen_settings() {
    let count = |channel| {
        SettingKey::all()
            .filter(|key| key.exists_in(channel))
            .count()
    };
    assert_eq!(count(ChannelType::Voice), 15);
    assert_eq!(count(ChannelType::Text), 9);
}

#[test]
fn the_requests_on_the_settings_have_this_shape() {
    assert_settings_request(
        SettingsRequest::FetchSettings {
            scope: server_scope(),
        },
        json!({"type": "fetch_settings", "scope": {"kind": "server"}}),
    );
    assert_settings_request(
        SettingsRequest::ResetSettings {
            scope: category_scope(),
            confirmed: None,
        },
        json!({"type": "reset_settings", "scope": {"kind": "category", "category_id": 2},
               "confirmed": null}),
    );
    let channel = json!({"kind": "channel", "channel_id": 5});
    assert_settings_request(
        SettingsRequest::ResetSetting {
            scope: channel_scope(),
            key: SettingKey::Allowed {
                action: ChannelAction::SendFiles,
            },
            confirmed: None,
        },
        json!({"type": "reset_setting", "scope": channel, "setting": "allowed",
               "action": "send_files", "confirmed": null}),
    );
    assert_settings_request(
        SettingsRequest::ResetSetting {
            scope: channel_scope(),
            key: SettingKey::Bitrate,
            confirmed: None,
        },
        json!({"type": "reset_setting", "scope": channel, "setting": "bitrate", "confirmed": null}),
    );
}

#[test]
fn every_setting_is_set_with_its_value() {
    let bitrate = Bitrate::from_kbps(96).unwrap();
    let cases = [
        (
            SettingValue::Allowed {
                action: ChannelAction::View,
                roles: role_ids(&[4, 7]),
            },
            json!({"setting": "allowed", "action": "view", "roles": [4, 7]}),
        ),
        (
            SettingValue::Allowed {
                action: ChannelAction::Control,
                roles: role_ids(&[]),
            },
            json!({"setting": "allowed", "action": "control", "roles": []}),
        ),
        (
            SettingValue::History {
                history: HistoryMode::Full,
            },
            json!({"setting": "history", "history": "full"}),
        ),
        (
            SettingValue::Formatting {
                formatting: ChannelFormatting::Disabled,
            },
            json!({"setting": "formatting", "formatting": "disabled"}),
        ),
        (
            SettingValue::KeepFiles {
                keep_files: Retention::Days7,
            },
            json!({"setting": "keep_files", "keep_files": "days_7"}),
        ),
        (
            SettingValue::KeepMessages {
                keep_messages: Retention::Days30,
            },
            json!({"setting": "keep_messages", "keep_messages": "days_30"}),
        ),
        (
            SettingValue::Bitrate { bitrate },
            json!({"setting": "bitrate", "bitrate": 96}),
        ),
    ];
    for (value, mut expected) in cases {
        expected["type"] = json!("set_setting");
        expected["scope"] = json!({"kind": "server"});
        expected["confirmed"] = json!(null);
        let request = SettingsRequest::SetSetting {
            scope: server_scope(),
            value,
            confirmed: None,
        };
        assert_settings_request(request, expected);
    }
}

/// F611: an empty list of its own is not a list that follows.
#[test]
fn own_and_followed_values_are_told_apart() {
    let above = Followed {
        value: role_ids(&[4]),
        from: server_scope(),
    };
    let own = SettingState::Own {
        value: role_ids(&[]),
        above: Some(above.clone()),
    };
    assert_json(
        own,
        json!({"kind": "own", "value": [],
               "above": {"value": [4], "from": {"kind": "server"}}}),
    );
    assert_json(
        SettingState::Followed(above),
        json!({"kind": "followed", "value": [4], "from": {"kind": "server"}}),
    );
    assert_json(SettingExceptions::None, json!({"kind": "none"}));
    assert_json(
        SettingExceptions::One {
            channel_id: ChannelId::new(5).unwrap(),
        },
        json!({"kind": "one", "channel_id": 5}),
    );
    assert_json(
        SettingExceptions::Several { count: 3 },
        json!({"kind": "several", "count": 3}),
    );
    assert_json(
        ServerMessage::Settings(SettingsEvent::SettingsChanged),
        json!({"type": "settings_changed"}),
    );
}

fn heaviest<T: Clone>(value: T) -> Setting<T> {
    Setting {
        state: SettingState::Own {
            value: value.clone(),
            above: Some(Followed {
                value,
                from: SettingsScope::Category {
                    category_id: CategoryId::new(u64::MAX).unwrap(),
                },
            }),
        },
        exceptions: SettingExceptions::Several { count: u32::MAX },
    }
}

/// Non-functional target of V1.16: the settings of a scope with 50 roles, all
/// of them in each list, and in the list above, under 32 KiB.
#[test]
fn the_settings_of_a_scope_are_under_32_kib() {
    let all: Vec<u64> = (0..MAX_ROLES as u64).map(|rank| u64::MAX - rank).collect();
    let allowed = ChannelAction::ALL.map(|action| ActionSetting {
        action,
        roles: heaviest(role_ids(&all)),
    });
    let settings = ScopeSettings {
        allowed: ActionSettings::new(allowed.to_vec()).unwrap(),
        history: heaviest(HistoryMode::SinceJoin),
        formatting: heaviest(ChannelFormatting::Disabled),
        keep_files: heaviest(Retention::Days365),
        keep_messages: heaviest(Retention::Days365),
        bitrate: Some(heaviest(Bitrate::from_kbps(128).unwrap())),
    };
    let message = ServerMessage::Settings(SettingsEvent::Settings {
        scope: channel_scope(),
        settings: Box::new(settings),
    });
    let size = serde_json::to_string(&message).unwrap().len();
    println!("settings of a scope with 50 roles: {size} bytes");
    assert!(size < 32 * 1024, "{size} bytes");
    let read = serde_json::to_value(&message).unwrap();
    assert_json(message, read);
}
