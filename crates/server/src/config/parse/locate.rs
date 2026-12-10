//! Finds in the text the place of an element of the document, to locate
//! an error discovered after parsing (duplicate, unknown identifier).

use disvoice_protocol::{CategoryId, ChannelId, PublicKey};
use toml_edit::{Document, Item, Table, Value};

use super::super::document::DocumentError;
use super::super::vocabulary as word;
use super::Location;

/// Element of the file to find.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Element {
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

impl Element {
    /// Element at fault in an inconsistency of the document.
    pub(crate) fn of_error(error: &DocumentError) -> Self {
        match error {
            DocumentError::DuplicateAdmin(key) => Element::Admin(*key),
            DocumentError::DuplicateBan(key) => Element::Ban(*key),
            DocumentError::DuplicateChannelId(id) => Element::Channel(*id),
            DocumentError::DuplicateCategoryId(id) => Element::Category(*id),
            DocumentError::SamePorts => Element::AudioPort,
        }
    }
}

/// Position of the `occurrence`-th appearance (from 0) of
/// the element, if the text is TOML and contains it.
pub(crate) fn locate(text: &str, element: &Element, occurrence: usize) -> Option<Location> {
    let document = Document::parse(text).ok()?;
    let root = document.as_table();
    let span = match element {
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

fn id_matches(value: &Value, id: u64) -> bool {
    value
        .as_integer()
        .and_then(|candidate| u64::try_from(candidate).ok())
        == Some(id)
}
