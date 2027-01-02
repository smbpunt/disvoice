//! Every field that a file should not have, said at once: going back to an older
//! server leaves as many as the more recent one had added.

use toml_edit::{Item, Table};

use super::super::vocabulary as word;
use super::{ParseError, Problem};

/// The most names that an error quotes: it must fit in a message to a client.
const MAX_QUOTED: usize = 10;

/// The same error; the one of an unknown field also names the others of `root`.
pub(super) fn with_others(error: ParseError, root: &Table) -> ParseError {
    let Problem::UnknownField(first) = &error.problem else {
        return error;
    };
    let mut names = vec![first.as_str()];
    for name in unknown(root) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if names.len() == 1 {
        return error;
    }
    let quoted = names.iter().take(MAX_QUOTED);
    let mut quoted: Vec<String> = quoted.map(|name| format!("« {name} »")).collect();
    if names.len() > MAX_QUOTED {
        quoted.push("…".to_owned());
    }
    ParseError {
        problem: Problem::UnknownFields(quoted.join(", ")),
        ..error
    }
}

/// Names of the unknown fields, those of the root first.
fn unknown(root: &Table) -> Vec<&str> {
    let settings = |own: &[&'static str]| [own, word::SETTING_KEYS].concat();
    let (channel, category) = (settings(word::CHANNEL_KEYS), settings(word::CATEGORY_KEYS));
    let mut found = outside(root, word::ROOT_KEYS);
    for (section, allowed) in word::SECTIONS {
        let table = root.get(section).and_then(Item::as_table);
        found.extend(table.into_iter().flat_map(|table| outside(table, allowed)));
    }
    let mut add = |parent, key, allowed: &[&str]| {
        found.extend(blocks(parent, key).flat_map(|block| outside(block, allowed)));
    };
    add(root, word::ROLES, word::ROLE_KEYS);
    add(root, word::BANS, word::BAN_KEYS);
    add(root, word::CHANNELS, &channel);
    add(root, word::CATEGORIES, &category);
    for category in blocks(root, word::CATEGORIES) {
        add(category, word::CHANNELS, &channel);
    }
    found
}

/// Names of the fields of a table that are not among `allowed`.
fn outside<'a>(table: &'a Table, allowed: &[&str]) -> Vec<&'a str> {
    let names = table.iter().map(|(name, _)| name);
    names.filter(|name| !allowed.contains(name)).collect()
}

/// The `[[key]]` blocks of a table.
fn blocks<'a>(parent: &'a Table, key: &str) -> impl Iterator<Item = &'a Table> {
    let blocks = parent.get(key).and_then(Item::as_array_of_tables);
    blocks.into_iter().flatten()
}
