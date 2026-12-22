//! TOML blocks of a document (network, ban, channel, category),
//! shared by the rendering of a new file and the patching of an
//! existing file.

use crate::server_info::DirectFeatures;
use disvoice_protocol::{
    BanExpiry, CategoryId, CategoryName, ChannelKind, FeatureState, GifLibraryState,
    PriorityAttenuation, ProfileFeatures, PublicKey, QuotaBytes, Retention, StorageLimits,
};
use toml_edit::{Array, Item, Key, Table, Value};

use super::super::NetworkConfig;
use super::super::datetime::from_timestamp;
use super::super::document::{BanEntry, ChannelEntry, ChannelSettings};
use super::super::vocabulary as word;
use super::{comments, integer};

/// With or without comments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    /// Each block and each field preceded by its explanation.
    Commented,
    /// No comment (canonical form).
    Bare,
}

/// Comment lines, each prefixed with "# ".
fn comment_lines(comment: &str) -> String {
    comment.lines().map(|line| format!("# {line}\n")).collect()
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

/// Gives a field its value: an existing field keeps its formatting
/// and its end-of-line comment, a new field is added with
/// its comment.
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
fn retention_value(retention: Retention) -> Value {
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

/// Writes type, bitrate, sharing right, history, access, formatting, file
/// setting and retention of a channel.
pub(crate) fn apply_channel_settings(table: &mut Table, settings: &ChannelSettings, style: Style) {
    let kind = Value::from(word::channel_type_word(settings.kind.channel_type()));
    set_field(table, word::TYPE, kind, comments::CHANNEL_TYPE, style);
    match settings.kind {
        ChannelKind::Voice { bitrate, share } => {
            let kbps = Value::from(i64::from(bitrate.kbps()));
            set_field(table, word::BITRATE, kbps, comments::CHANNEL_BITRATE, style);
            let share = Value::from(word::share_word(share));
            set_field(table, word::SHARE, share, comments::CHANNEL_SHARE, style);
        }
        ChannelKind::Text => {
            table.remove(word::BITRATE);
            table.remove(word::SHARE);
        }
    }
    let history = Value::from(word::history_word(settings.history));
    set_field(
        table,
        word::HISTORY,
        history,
        comments::CHANNEL_HISTORY,
        style,
    );
    let audience = Value::from(word::audience_word(settings.audience));
    set_field(
        table,
        word::AUDIENCE,
        audience,
        comments::CHANNEL_AUDIENCE,
        style,
    );
    let formatting = Value::from(word::formatting_word(settings.formatting));
    set_field(
        table,
        word::FORMATTING,
        formatting,
        comments::CHANNEL_FORMATTING,
        style,
    );
    let files = Value::from(word::files_word(settings.files));
    set_field(table, word::FILES, files, comments::CHANNEL_FILES, style);
    apply_retention(table, settings, style);
}

/// `keep_files` and `keep_messages`, always written (F258).
fn apply_retention(table: &mut Table, settings: &ChannelSettings, style: Style) {
    let files = retention_value(settings.keep_files);
    set_field(table, word::KEEP_FILES, files, comments::KEEP_FILES, style);
    let messages = retention_value(settings.keep_messages);
    let comment = comments::KEEP_MESSAGES;
    set_field(table, word::KEEP_MESSAGES, messages, comment, style);
}

/// `[[categories]]` block, without its channels.
pub(crate) fn category_table(id: Option<CategoryId>, name: &CategoryName, style: Style) -> Table {
    let mut table = Table::new();
    header_decor(&mut table, comments::CATEGORY, style);
    if let Some(id) = id {
        set_field(&mut table, word::ID, integer(id.get()), comments::ID, style);
    }
    let name = Value::from(name.as_str());
    set_field(&mut table, word::NAME, name, comments::CATEGORY_NAME, style);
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
