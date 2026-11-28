//! Retrouve dans le texte l'endroit d'un élément du document, pour situer
//! une erreur découverte après l'analyse (doublon, identifiant inconnu).

use disvoice_protocol::{CategoryId, ChannelId, PublicKey};
use toml_edit::{Document, Item, Table, Value};

use super::super::document::DocumentError;
use super::super::vocabulary as word;
use super::Location;

/// Élément du fichier à retrouver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Element {
    /// Une clé de la liste `admins`.
    Admin(PublicKey),
    /// Le bloc `[[bans]]` d'une clé.
    Ban(PublicKey),
    /// Le bloc d'un canal, par son identifiant.
    Channel(ChannelId),
    /// Le bloc d'une catégorie, par son identifiant.
    Category(CategoryId),
    /// Le port audio de `[network]`.
    AudioPort,
}

impl Element {
    /// Élément en cause dans une incohérence du document.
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

/// Position de la `occurrence`-ième apparition (à partir de 0) de
/// l'élément, si le texte est du TOML et la contient.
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

/// Blocs `[[key]]` d'une table, ou aucun.
fn tables<'a>(table: &'a Table, key: &str) -> impl Iterator<Item = &'a Table> {
    table
        .get(key)
        .and_then(Item::as_array_of_tables)
        .into_iter()
        .flat_map(|array| array.iter())
}

/// Plage du champ `field` du `occurrence`-ième bloc dont ce champ convient.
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
