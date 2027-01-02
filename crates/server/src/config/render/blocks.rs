//! TOML blocks of a document (network, ban, channel, category),
//! shared by the rendering of a new file and the patching of an
//! existing file.

use crate::server_info::DirectFeatures;
use disvoice_protocol::{
    BanExpiry, CategoryId, CategoryName, FeatureState, GifLibraryState, PriorityAttenuation,
    ProfileFeatures, PublicKey, QuotaBytes, Retention, StorageLimits,
};
use toml_edit::{Array, Item, Key, Table, Value};

use super::super::NetworkConfig;
use super::super::datetime::from_timestamp;
use super::super::document::{BanEntry, ChannelEntry, NamedOwn};
use super::super::vocabulary as word;
use super::settings::{apply_channel_settings, apply_own};
use super::{comments, integer};

/// With or without comments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    /// Each block and each field preceded by its explanation.
    Commented,
    /// No comment (canonical form).
    Bare,
}

/// Comment lines, each prefixed with "# "; an empty one is a bare "#".
fn comment_lines(comment: &str) -> String {
    let lines = comment.lines();
    lines
        .map(|line| format!("{}\n", format!("# {line}").trim_end()))
        .collect()
}

/// Comment placed before a block header.
pub(super) fn header_decor(table: &mut Table, comment: &str, style: Style) {
    if style == Style::Commented {
        table
            .decor_mut()
            .set_prefix(format!("\n{}", comment_lines(comment)));
    }
}

/// Key preceded by its comment.
fn commented_key(name: &str, comment: &str, style: Style) -> Key {
    let mut key = Key::new(name);
    if style == Style::Commented {
        key.leaf_decor_mut().set_prefix(comment_lines(comment));
    }
    key
}

/// Gives a field its value: an existing field keeps its end-of-line comment,
/// and stays as it is written if it already says this value (F632); a new
/// field is added with its comment.
pub(crate) fn set_field(
    table: &mut Table,
    name: &str,
    mut new: Value,
    comment: &str,
    style: Style,
) {
    match table.get_mut(name) {
        Some(item) => {
            if let Some(old) = item.as_value() {
                if same_value(old, &new) {
                    return;
                }
                *new.decor_mut() = old.decor().clone();
            }
            *item = Item::Value(new);
        }
        None => {
            let key = commented_key(name, comment, style);
            table.insert_formatted(&key, Item::Value(new));
        }
    }
}

/// Do two values say the same thing, however each is written: quotes, spaces,
/// line breaks and comments inside a list? In doubt, no.
pub(super) fn same_value(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::String(old), Value::String(new)) => old.value() == new.value(),
        (Value::Integer(old), Value::Integer(new)) => old.value() == new.value(),
        (Value::Float(old), Value::Float(new)) => old.value() == new.value(),
        (Value::Boolean(old), Value::Boolean(new)) => old.value() == new.value(),
        (Value::Datetime(old), Value::Datetime(new)) => old.value() == new.value(),
        (Value::Array(old), Value::Array(new)) => {
            let mut pairs = old.iter().zip(new);
            old.len() == new.len() && pairs.all(|(old, new)| same_value(old, new))
        }
        _ => false,
    }
}

/// List of the admins, on one line.
pub(crate) fn admins_value(admins: &[PublicKey]) -> Value {
    Value::Array(admins.iter().map(PublicKey::to_hex).collect::<Array>())
}

/// `[network]` section.
pub(crate) fn network_table(network: &NetworkConfig, style: Style) -> Table {
    let mut table = Table::new();
    header_decor(&mut table, comments::NETWORK, style);
    apply_network(&mut table, network, style);
    table
}

/// Writes the network settings in an existing or new section.
pub(crate) fn apply_network(table: &mut Table, network: &NetworkConfig, style: Style) {
    let address = Value::from(network.bind_address.to_string());
    set_field(
        table,
        word::BIND_ADDRESS,
        address,
        comments::BIND_ADDRESS,
        style,
    );
    let websocket = Value::from(i64::from(network.websocket_port));
    set_field(
        table,
        word::WEBSOCKET_PORT,
        websocket,
        comments::WEBSOCKET_PORT,
        style,
    );
    let audio = Value::from(i64::from(network.audio_port));
    set_field(table, word::AUDIO_PORT, audio, comments::AUDIO_PORT, style);
    match &network.public_audio_address {
        Some(public) => {
            let public = Value::from(public.to_string());
            set_field(
                table,
                word::PUBLIC_AUDIO_ADDRESS,
                public,
                comments::PUBLIC_AUDIO,
                style,
            );
        }
        None => {
            table.remove(word::PUBLIC_AUDIO_ADDRESS);
        }
    }
}

/// `[storage]` section.
pub(crate) fn storage_table(limits: &StorageLimits, style: Style) -> Table {
    let mut table = Table::new();
    header_decor(&mut table, comments::STORAGE, style);
    apply_storage(&mut table, limits, style);
    table
}

/// Size in mebibytes: whole when it is, decimal otherwise (exact: a
/// number of bytes divided by a power of two).
fn mebibytes(bytes: u64) -> Value {
    const MIB: u64 = super::super::parse::MIB;
    if bytes.is_multiple_of(MIB) {
        integer(bytes / MIB)
    } else {
        Value::from(bytes as f64 / MIB as f64)
    }
}

/// Writes the maximum size, the quotas and the alert threshold; no quota:
/// no line.
pub(crate) fn apply_storage(table: &mut Table, limits: &StorageLimits, style: Style) {
    let max = mebibytes(limits.max_file_bytes.get());
    set_field(table, word::MAX_FILE_MB, max, comments::MAX_FILE_MB, style);
    let quotas = [
        (
            word::TOTAL_QUOTA_MB,
            limits.total_quota_bytes,
            comments::TOTAL_QUOTA_MB,
        ),
        (
            word::MEMBER_QUOTA_MB,
            limits.member_quota_bytes,
            comments::MEMBER_QUOTA_MB,
        ),
    ];
    for (key, quota, comment) in quotas {
        match quota.map(QuotaBytes::get) {
            Some(bytes) => set_field(table, key, mebibytes(bytes), comment, style),
            None => {
                table.remove(key);
            }
        }
    }
    let alert = integer(limits.alert_percent.get());
    set_field(
        table,
        word::ALERT_PERCENT,
        alert,
        comments::ALERT_PERCENT,
        style,
    );
}

/// Writes the state of the GIF library (F252), always.
pub(crate) fn apply_gif_library(table: &mut Table, state: GifLibraryState, style: Style) {
    let value = Value::from(word::gif_library_word(state));
    set_field(
        table,
        word::GIF_LIBRARY,
        value,
        comments::GIF_LIBRARY,
        style,
    );
}

/// `[profile]` section (F312).
pub(crate) fn profile_table(features: ProfileFeatures, style: Style) -> Table {
    let mut table = Table::new();
    header_decor(&mut table, comments::PROFILE, style);
    apply_profile(&mut table, features, style);
    table
}

/// Writes the three parts of the profile, always: `true` when enabled.
pub(crate) fn apply_profile(table: &mut Table, features: ProfileFeatures, style: Style) {
    let parts = [
        (word::PHOTOS, features.photos, comments::PHOTOS),
        (word::LINKS, features.links, comments::LINKS),
        (word::TAGLINES, features.taglines, comments::TAGLINES),
    ];
    write_switches(table, parts, style);
}

/// `[direct_messages]` section (F367).
pub(crate) fn direct_table(features: DirectFeatures, keep: Retention, style: Style) -> Table {
    let mut table = Table::new();
    header_decor(&mut table, comments::DIRECT_MESSAGES, style);
    apply_direct(&mut table, features, style);
    apply_direct_keep(&mut table, keep, style);
    table
}

/// `keep` of `[direct_messages]`, always written (F368).
pub(crate) fn apply_direct_keep(table: &mut Table, keep: Retention, style: Style) {
    let value = retention_value(keep);
    set_field(table, word::KEEP, value, comments::DIRECT_KEEP, style);
}

/// Writes both switches, always: `true` when enabled.
pub(crate) fn apply_direct(table: &mut Table, features: DirectFeatures, style: Style) {
    let parts = [
        (word::ENABLED, features.messages, comments::DIRECT_ENABLED),
        (word::GROUPS, features.groups, comments::DIRECT_GROUPS),
    ];
    write_switches(table, parts, style);
}

/// `server_photo` next to the name, always written: `true` when enabled
/// (F366, F367).
pub(crate) fn apply_server_photo(root: &mut Table, state: FeatureState, style: Style) {
    let part = [(word::SERVER_PHOTO, state, comments::SERVER_PHOTO)];
    write_switches(root, part, style);
}

/// `priority_attenuation_percent` next to the bitrate of the shares, always
/// written (F438).
pub(crate) fn apply_priority_attenuation(
    root: &mut Table,
    attenuation: PriorityAttenuation,
    style: Style,
) {
    let percent = Value::from(i64::from(attenuation.percent()));
    let (key, comment) = (word::PRIORITY_ATTENUATION, comments::PRIORITY_ATTENUATION);
    set_field(root, key, percent, comment, style);
}

/// One boolean field per switch, with its comment.
pub(super) fn write_switches<const N: usize>(
    table: &mut Table,
    parts: [(&str, FeatureState, &str); N],
    style: Style,
) {
    for (key, state, comment) in parts {
        let enabled = match state {
            FeatureState::Enabled => true,
            FeatureState::Disabled => false,
        };
        set_field(table, key, Value::from(enabled), comment, style);
    }
}

/// Retention as written in the file: « forever » or a number of days.
pub(super) fn retention_value(retention: Retention) -> Value {
    match word::retention_days(retention) {
        Some(days) => Value::from(days),
        None => Value::from(word::FOREVER),
    }
}

/// `[[bans]]` block.
pub(crate) fn ban_table(ban: &BanEntry, style: Style) -> Table {
    let mut table = Table::new();
    header_decor(&mut table, comments::BAN, style);
    let key = Value::from(ban.public_key.to_hex());
    set_field(&mut table, word::PUBLIC_KEY, key, comments::BAN_KEY, style);
    apply_ban_expiry(&mut table, ban.expiry, style);
    table
}

/// Writes the end of a ban; permanent: no date.
pub(crate) fn apply_ban_expiry(table: &mut Table, expiry: BanExpiry, style: Style) {
    match expiry {
        BanExpiry::Permanent => {
            table.remove(word::EXPIRES);
        }
        BanExpiry::Until { at } => {
            let date = Value::from(from_timestamp(at));
            set_field(table, word::EXPIRES, date, comments::BAN_EXPIRES, style);
        }
    }
}

/// Channel block, preceded by `header`.
pub(crate) fn channel_table(channel: &ChannelEntry, style: Style, header: &str) -> Table {
    let mut table = Table::new();
    header_decor(&mut table, header, style);
    if let Some(id) = channel.id {
        set_field(&mut table, word::ID, integer(id.get()), comments::ID, style);
    }
    let name = Value::from(channel.name.as_str());
    set_field(&mut table, word::NAME, name, comments::CHANNEL_NAME, style);
    apply_channel_settings(&mut table, &channel.settings, style);
    table
}

/// `[[categories]]` block, without its channels.
pub(crate) fn category_table(
    id: Option<CategoryId>,
    (name, own): (&CategoryName, &NamedOwn),
    style: Style,
) -> Table {
    let mut table = Table::new();
    header_decor(&mut table, comments::CATEGORY, style);
    if let Some(id) = id {
        set_field(&mut table, word::ID, integer(id.get()), comments::ID, style);
    }
    let name = Value::from(name.as_str());
    set_field(&mut table, word::NAME, name, comments::CATEGORY_NAME, style);
    apply_own(&mut table, own, style);
    table
}

/// Adds the identifier at the head of a block that had none, keeping
/// its comments (element created from the file, F77).
pub(crate) fn prepend_id(table: &mut Table, id: u64) {
    let mut rebuilt = Table::new();
    *rebuilt.decor_mut() = table.decor().clone();
    rebuilt.set_position(table.position());
    let key = commented_key(word::ID, comments::ID, Style::Commented);
    rebuilt.insert_formatted(&key, Item::Value(integer(id)));
    let names: Vec<String> = table.iter().map(|(name, _)| name.to_owned()).collect();
    for name in names {
        if let Some((key, item)) = table.get_key_value(&name) {
            rebuilt.insert_formatted(key, item.clone());
        }
    }
    *table = rebuilt;
}
