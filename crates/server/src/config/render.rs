//! Rendering of a document into a new TOML file, fully commented so
//! that an LLM understands it without other docs (F51 extended), and canonical form
//! without comments for the revision.

use toml_edit::{ArrayOfTables, DocumentMut, Item, Table};

use super::document::{ConfigDocument, SUPPORTED_VERSION};
use super::vocabulary as word;

pub(crate) use blocks::{
    Style, admins_value, apply_ban_expiry, apply_direct, apply_direct_keep, apply_gif_library,
    apply_network, apply_priority_attenuation, apply_profile, apply_server_photo, apply_storage,
    ban_table, category_table, channel_table, direct_table, prepend_id, profile_table, set_field,
    storage_table,
};

mod blocks;
pub(crate) mod comments;
mod playback;
mod previews;
mod roles;
mod settings;
mod video;

pub(crate) use playback::{apply_companion_key, apply_playback, playback_table};
pub(crate) use previews::{apply_preview_domains, apply_previews, previews_table};
pub(crate) use roles::{apply_role, change_role, name_role, role_table};
pub(crate) use settings::{change_channel_settings, change_defaults, change_own, defaults_table};
pub(crate) use video::change_video_limits;

/// New file, fully commented.
pub(crate) fn render(document: &ConfigDocument) -> String {
    build(document, Style::Commented).to_string()
}

/// Canonical form: same content, without comments.
pub(crate) fn canonical(document: &ConfigDocument) -> String {
    build(document, Style::Bare).to_string()
}

/// The file as a tree, each option with its value and, unless bare, its comment.
pub(super) fn build(document: &ConfigDocument, style: Style) -> DocumentMut {
    let mut toml = DocumentMut::new();
    let root = toml.as_table_mut();
    if style == Style::Commented {
        root.decor_mut().set_prefix(comments::HEADER);
    }
    root_fields(root, document, style);
    let network = blocks::network_table(document.network(), style);
    root.insert(word::NETWORK, Item::Table(network));
    let roles = document.roles().iter().map(|role| role_table(role, style));
    insert_tables(root, word::ROLES, roles);
    let defaults = defaults_table(document.defaults(), style);
    root.insert(word::DEFAULTS, Item::Table(defaults));
    let mut storage = storage_table(&document.settings().storage, style);
    apply_gif_library(&mut storage, document.settings().gif_library, style);
    root.insert(word::STORAGE, Item::Table(storage));
    let profile = profile_table(document.settings().profile, style);
    root.insert(word::PROFILE, Item::Table(profile));
    let settings = document.settings();
    let direct = direct_table(settings.direct, settings.direct_keep, style);
    root.insert(word::DIRECT_MESSAGES, Item::Table(direct));
    let previews = previews_table(settings.link_previews, document.preview_domains(), style);
    root.insert(word::LINK_PREVIEWS, Item::Table(previews));
    let playback = playback_table(settings.playback, style);
    root.insert(word::PLAYBACK, Item::Table(playback));
    let bans = document.bans().iter().map(|ban| ban_table(ban, style));
    insert_tables(root, word::BANS, bans);
    let channels = document.channels().iter();
    let channels = channels.map(|channel| channel_table(channel, style, comments::ROOT_CHANNEL));
    insert_tables(root, word::CHANNELS, channels);
    let categories = document.categories().iter().map(|category| {
        let mut table = category_table(category.id, (&category.name, &category.own), style);
        let channels = category.channels.iter();
        let channels =
            channels.map(|channel| channel_table(channel, style, comments::CATEGORY_CHANNEL));
        insert_tables(&mut table, word::CHANNELS, channels);
        table
    });
    insert_tables(root, word::CATEGORIES, categories);
    renumber(&mut toml);
    toml
}

/// Root fields: version, settings, admins.
fn root_fields(root: &mut Table, document: &ConfigDocument, style: Style) {
    let settings = document.settings();
    let version = toml_edit::Value::from(SUPPORTED_VERSION);
    set_field(
        root,
        word::CONFIG_VERSION,
        version,
        comments::VERSION,
        style,
    );
    let name = toml_edit::Value::from(settings.name.as_str());
    set_field(root, word::NAME, name, comments::NAME, style);
    apply_server_photo(root, settings.server_photo, style);
    let max_users = integer(u64::try_from(settings.max_users.get()).unwrap_or(u64::MAX));
    set_field(root, word::MAX_USERS, max_users, comments::MAX_USERS, style);
    video::apply_video_limits(root, settings.video, style);
    apply_priority_attenuation(root, settings.priority_attenuation, style);
    let admins = admins_value(document.admins());
    set_field(root, word::ADMINS, admins, comments::ADMINS, style);
}

/// Adds `[[key]]` blocks, if there are any.
fn insert_tables(table: &mut Table, key: &str, tables: impl Iterator<Item = Table>) {
    let array: ArrayOfTables = tables.collect();
    if !array.is_empty() {
        table.insert(key, Item::ArrayOfTables(array));
    }
}

/// Numbers the tables in document order: `toml_edit` writes them
/// in the order of these numbers, and a moved table would otherwise keep its
/// original place.
pub(crate) fn renumber(document: &mut DocumentMut) {
    let mut next = 1;
    number_tables(document.as_table_mut(), &mut next);
}

fn number_tables(table: &mut Table, next: &mut isize) {
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(child) => number_one(child, next),
            Item::ArrayOfTables(array) => {
                for child in array.iter_mut() {
                    number_one(child, next);
                }
            }
            Item::None | Item::Value(_) => {}
        }
    }
}

fn number_one(table: &mut Table, next: &mut isize) {
    table.set_position(Some(*next));
    *next += 1;
    number_tables(table, next);
}

/// TOML value of a positive integer (identifier).
pub(crate) fn integer(value: u64) -> toml_edit::Value {
    toml_edit::Value::from(i64::try_from(value).unwrap_or(i64::MAX))
}
