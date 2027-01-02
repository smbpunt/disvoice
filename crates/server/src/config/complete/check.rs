//! What a completed file must still say, read again from its text.

use std::collections::BTreeMap;

use toml_edit::{DocumentMut, Table};

use super::super::document::ConfigDocument;
use super::super::render::{Style, build};
use super::ConfigOption;

/// Every table and every value of a text, by its path.
type Content = BTreeMap<Vec<String>, String>;

/// Does `completed` say all that `text` does and, besides, nothing but `added`?
pub(super) fn adds_only(text: &str, completed: &str, added: &[ConfigOption]) -> bool {
    let (Some(before), Some(mut after)) = (content(text), content(completed)) else {
        return false;
    };
    for option in added {
        let section = option.section.map(|section| vec![section.to_owned()]);
        let mut path = section.clone().unwrap_or_default();
        path.push(option.key.to_owned());
        if after.remove(&path).is_none() {
            return false;
        }
        if let Some(section) = section
            && !before.contains_key(&section)
        {
            after.remove(&section);
        }
    }
    before == after
}

/// Does `document` have the same `options` as `state`?
pub(super) fn says(
    document: &ConfigDocument,
    state: &ConfigDocument,
    options: &[ConfigOption],
) -> bool {
    let (document, state) = (build(document, Style::Bare), build(state, Style::Bare));
    let value = |of: &DocumentMut, option: &ConfigOption| {
        let root = of.as_table();
        let table = match option.section {
            Some(section) => root.get(section)?.as_table()?,
            None => root,
        };
        Some(table.get(option.key)?.as_value()?.to_string())
    };
    options
        .iter()
        .all(|option| value(&document, option) == value(&state, option))
}

fn content(text: &str) -> Option<Content> {
    let toml: DocumentMut = text.parse().ok()?;
    let mut content = Content::new();
    collect(toml.as_table(), &[], &mut content);
    Some(content)
}

fn collect(table: &Table, path: &[String], content: &mut Content) {
    for (key, item) in table {
        let path = [path, &[key.to_owned()]].concat();
        if let Some(value) = item.as_value() {
            content.insert(path, value.to_string());
        } else if let Some(table) = item.as_table() {
            collect(table, &path, content);
            content.insert(path, String::new());
        } else if let Some(blocks) = item.as_array_of_tables() {
            for (rank, block) in blocks.iter().enumerate() {
                let path = [path.as_slice(), &[rank.to_string()]].concat();
                collect(block, &path, content);
                content.insert(path, String::new());
            }
        }
    }
}
