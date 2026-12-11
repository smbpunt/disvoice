//! TOML blocks of a document (network, ban, channel, category),
//! shared by the rendering of a new file and the patching of an
//! existing file.

use disvoice_protocol::{BanExpiry, CategoryId, CategoryName, ChannelKind, PublicKey};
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
fn header_decor(table: &mut Table, comment: &str, style: Style) {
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

/// Writes type, bitrate, sharing right, history, access, formatting and
/// file setting of a channel.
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
