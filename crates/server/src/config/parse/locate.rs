//! Finds in the text the place of an element of the document, to locate
//! an error discovered after parsing (duplicate, unknown identifier).

use disvoice_protocol::{CategoryId, ChannelId, PublicKey, RoleId, RoleKind, RoleName, SettingKey};
use toml_edit::{Document, Item, Table, Value};

use super::super::document::{DocumentError, RolesError};
use super::super::vocabulary as word;
use super::Location;

/// What is found of the roles; the names, whatever their case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RoleAt {
    /// The block of this identifier.
    Id(RoleId),
    /// The block of this name.
    Name(RoleName),
    /// The block of a built-in role.
    Kind(RoleKind),
    /// The parent of the role of this name.
    ParentOf(RoleName),
    /// The first block.
    First,
}

/// Element of the file to find.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Element {
    /// A role quoted by a list, by its name, whatever its case.
    Quote(RoleName),
    /// A `[[roles]]` block, or its parent.
    Role(RoleAt),
    /// A key of the `admins` list.
    Admin(PublicKey),
    /// The `[[bans]]` block of a key.
    Ban(PublicKey),
    /// The block of a channel, by its identifier.
    Channel(ChannelId),
    /// The block of a category, by its identifier.
    Category(CategoryId),
    /// The audio port of `[network]`.
    AudioPort,
}

/// Position of what makes the document inconsistent: a duplicate at its second
/// appearance.
pub(super) fn of_error(text: &str, error: &DocumentError) -> Option<Location> {
    let (element, occurrence) = match error {
        DocumentError::DuplicateAdmin(key) => (Element::Admin(*key), 1),
        DocumentError::DuplicateBan(key) => (Element::Ban(*key), 1),
        DocumentError::DuplicateChannelId(id) => (Element::Channel(*id), 1),
        DocumentError::DuplicateCategoryId(id) => (Element::Category(*id), 1),
        DocumentError::SamePorts => (Element::AudioPort, 0),
        DocumentError::Roles(error) => match error {
            RolesError::DuplicateId(id) => (Element::Role(RoleAt::Id(*id)), 1),
            RolesError::DuplicateName(name) => (Element::Role(RoleAt::Name(name.clone())), 1),
            RolesError::MissingBuiltIn(_) => (Element::Role(RoleAt::First), 0),
            RolesError::DuplicateBuiltIn(kind) => (Element::Role(RoleAt::Kind(*kind)), 1),
            RolesError::Misplaced(name) | RolesError::TooMany(name) => {
                (Element::Role(RoleAt::Name(name.clone())), 0)
            }
            RolesError::UnknownParent { role, .. }
            | RolesError::NeverParent { role, .. }
            | RolesError::Cycle(role) => (Element::Role(RoleAt::ParentOf(role.clone())), 0),
            RolesError::Unknown(name) | RolesError::NeverListed(name) => {
                (Element::Quote(name.clone()), 0)
            }
        },
    };
    locate(text, &element, occurrence)
}

/// Position of the `occurrence`-th appearance (from 0) of
/// the element, if the text is TOML and contains it.
pub(crate) fn locate(text: &str, element: &Element, occurrence: usize) -> Option<Location> {
    let document = Document::parse(text).ok()?;
    let root = document.as_table();
    let span = match element {
        Element::Quote(name) => listed_role(root, name, occurrence),
        Element::Role(at) => role_block(root, at, occurrence),
        Element::Admin(key) => root
            .get(word::ADMINS)
            .and_then(Item::as_array)
            .and_then(|admins| {
                admins
                    .iter()
                    .filter(|value| key_matches(value, key))
                    .nth(occurrence)
                    .and_then(Value::span)
            }),
        Element::Ban(key) => nth_field(
            tables(root, word::BANS),
            word::PUBLIC_KEY,
            occurrence,
            |v| key_matches(v, key),
        ),
        Element::Channel(id) => {
            let nested = tables(root, word::CATEGORIES).flat_map(|c| tables(c, word::CHANNELS));
            let channels = tables(root, word::CHANNELS).chain(nested);
            nth_field(channels, word::ID, occurrence, |v| id_matches(v, id.get()))
        }
        Element::Category(id) => {
            nth_field(tables(root, word::CATEGORIES), word::ID, occurrence, |v| {
                id_matches(v, id.get())
            })
        }
        Element::AudioPort => root
            .get(word::NETWORK)
            .and_then(|network| network.get(word::AUDIO_PORT))
            .and_then(Item::span),
    };
    span.map(|span| Location::of(text, span.start))
}

/// Range of the `occurrence`-th quote of this role in the lists of the file.
fn listed_role(root: &Table, name: &RoleName, occurrence: usize) -> Option<std::ops::Range<usize>> {
    let defaults = root.get(word::DEFAULTS).and_then(Item::as_table);
    let categories = tables(root, word::CATEGORIES);
    let blocks = defaults.into_iter().chain(tables(root, word::CHANNELS));
    let blocks = blocks
        .chain(categories.flat_map(|category| {
            std::iter::once(category).chain(tables(category, word::CHANNELS))
        }));
    let lists = blocks.flat_map(|block| {
        SettingKey::all().filter_map(|key| block.get(word::setting_key(key))?.as_array())
    });
    let mut quotes = lists
        .flat_map(|list| list.iter())
        .filter(|value| name_matches(value, name));
    quotes.nth(occurrence).and_then(Value::span)
}

/// Range of what an element of the roles names.
fn role_block(root: &Table, at: &RoleAt, occurrence: usize) -> Option<std::ops::Range<usize>> {
    let mut blocks = tables(root, word::ROLES);
    match at {
        RoleAt::Id(id) => nth_field(blocks, word::ID, occurrence, |v| id_matches(v, id.get())),
        RoleAt::Name(name) => nth_field(blocks, word::NAME, occurrence, |v| name_matches(v, name)),
        RoleAt::Kind(kind) => nth_field(blocks, word::KIND, occurrence, |v| {
            v.as_str().and_then(word::role_kind_from) == Some(*kind)
        }),
        RoleAt::ParentOf(name) => {
            let named = |block: &&Table| {
                let own = block.get(word::NAME).and_then(Item::as_value);
                own.is_some_and(|own| name_matches(own, name))
            };
            blocks.find(named)?.get(word::PARENT)?.span()
        }
        RoleAt::First => blocks.next()?.span(),
    }
}

/// `[[key]]` blocks of a table, or none.
fn tables<'a>(table: &'a Table, key: &str) -> impl Iterator<Item = &'a Table> {
    table
        .get(key)
        .and_then(Item::as_array_of_tables)
        .into_iter()
        .flat_map(|array| array.iter())
}

/// Range of the field `field` of the `occurrence`-th block for which this field matches.
fn nth_field<'a>(
    tables: impl Iterator<Item = &'a Table>,
    field: &str,
    occurrence: usize,
    matches: impl Fn(&Value) -> bool,
) -> Option<std::ops::Range<usize>> {
    tables
        .filter_map(|table| table.get(field).and_then(Item::as_value))
        .filter(|value| matches(value))
        .nth(occurrence)
        .and_then(Value::span)
}

fn key_matches(value: &Value, key: &PublicKey) -> bool {
    value
        .as_str()
        .and_then(|text| PublicKey::from_hex(text).ok())
        .is_some_and(|candidate| candidate == *key)
}

fn name_matches(value: &Value, name: &RoleName) -> bool {
    let candidate = value.as_str().and_then(|text| RoleName::new(text).ok());
    candidate.is_some_and(|candidate| candidate.key() == name.key())
}

fn id_matches(value: &Value, id: u64) -> bool {
    value
        .as_integer()
        .and_then(|candidate| u64::try_from(candidate).ok())
        == Some(id)
}
