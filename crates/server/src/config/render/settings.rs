//! Settings of the channels in their block: `[defaults]` has them all, a
//! category or a channel only its own (F604, F611).

use disvoice_protocol::{ChannelType, SettingKey};
use toml_edit::{Array, Table, Value};

use super::super::document::{ChannelSettings, NamedDefaults, NamedOwn, RoleNames};
use super::super::vocabulary as word;
use super::blocks::{Style, header_decor, retention_value, set_field};
use super::comments;

/// `[defaults]` section.
pub(crate) fn defaults_table(defaults: &NamedDefaults, style: Style) -> Table {
    let mut table = Table::new();
    header_decor(&mut table, comments::DEFAULTS, style);
    for key in SettingKey::all() {
        write(&mut table, key, default_value(defaults, key), style);
    }
    table
}

/// Writes the settings of the server that changed, and no other: the file may
/// say something else that is not applied yet.
pub(crate) fn change_defaults(
    table: &mut Table,
    (from, to): (&NamedDefaults, &NamedDefaults),
    style: Style,
) {
    for key in SettingKey::all() {
        let value = default_value(to, key);
        if default_value(from, key).to_string() != value.to_string() {
            write(table, key, value, style);
        }
    }
}

/// Writes the type of a channel, then the settings that it has.
pub(crate) fn apply_channel_settings(table: &mut Table, settings: &ChannelSettings, style: Style) {
    write_type(table, settings.channel_type, style);
    apply_own(table, &settings.own, style);
}

/// Writes what changed of a channel. A type that is not the same is written
/// too, for the plan to refuse it (`plan::check_types`).
pub(crate) fn change_channel_settings(
    table: &mut Table,
    (from, to): (&ChannelSettings, &ChannelSettings),
    style: Style,
) {
    if from.channel_type != to.channel_type {
        write_type(table, to.channel_type, style);
    }
    change_own(table, (&from.own, &to.own), style);
}

fn write_type(table: &mut Table, channel_type: ChannelType, style: Style) {
    let word = Value::from(word::channel_type_word(channel_type));
    set_field(table, word::TYPE, word, comments::CHANNEL_TYPE, style);
}

/// Writes the settings that a new category or channel has.
pub(crate) fn apply_own(table: &mut Table, own: &NamedOwn, style: Style) {
    change_own(table, (&NamedOwn::default(), own), style);
}

/// Writes the settings of a category or of a channel that changed, and no
/// other; one that follows again loses its line.
pub(crate) fn change_own(table: &mut Table, (from, to): (&NamedOwn, &NamedOwn), style: Style) {
    let text = |value: &Option<Value>| value.as_ref().map(Value::to_string);
    for key in SettingKey::all() {
        let value = own_value(to, key);
        if text(&own_value(from, key)) == text(&value) {
            continue;
        }
        match value {
            Some(value) => write(table, key, value, style),
            None => {
                table.remove(word::setting_key(key));
            }
        }
    }
}

fn write(table: &mut Table, key: SettingKey, value: Value, style: Style) {
    set_field(
        table,
        word::setting_key(key),
        value,
        comments::setting(key),
        style,
    );
}

fn default_value(defaults: &NamedDefaults, key: SettingKey) -> Value {
    match key {
        SettingKey::Allowed { action } => list_value(defaults.allowed.get(action)),
        SettingKey::History => word::history_word(defaults.history).into(),
        SettingKey::Formatting => word::formatting_word(defaults.formatting).into(),
        SettingKey::KeepFiles => retention_value(defaults.keep_files),
        SettingKey::KeepMessages => retention_value(defaults.keep_messages),
        SettingKey::Bitrate => i64::from(defaults.bitrate.kbps()).into(),
    }
}

fn own_value(own: &NamedOwn, key: SettingKey) -> Option<Value> {
    match key {
        SettingKey::Allowed { action } => own.allowed.get(action).own().map(list_value),
        SettingKey::History => own.history.own().map(|h| word::history_word(*h).into()),
        SettingKey::Formatting => {
            let formatting = own.formatting.own();
            formatting.map(|formatting| word::formatting_word(*formatting).into())
        }
        SettingKey::KeepFiles => own.keep_files.own().map(|keep| retention_value(*keep)),
        SettingKey::KeepMessages => own.keep_messages.own().map(|keep| retention_value(*keep)),
        SettingKey::Bitrate => own.bitrate.own().map(|rate| i64::from(rate.kbps()).into()),
    }
}

/// Names of the roles, on one line; none: `[]`, the admins alone.
fn list_value(roles: &RoleNames) -> Value {
    let names = roles.as_slice().iter().map(|name| name.as_str());
    Value::Array(names.collect::<Array>())
}
