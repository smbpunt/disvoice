//! Configuration file of a server that did not know some options (F627): taken
//! out of the file and of the last synchronized version, as if an older server
//! had written both.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use toml_edit::{Document, Item, Table};

use super::unwritable::paths_apart;
use super::{Paths, logs, start_mirrored};
use crate::common::Client;

/// A file annotated by hand, whose options all have another value than that of
/// a new server.
const ANNOTATED: &str = include_str!("../../src/config/engine_tests/annotated.toml");

/// Section, none for the root, and key of an option.
pub type Name = (Option<String>, String);

/// The option `name`, written `section.key`.
pub fn option(name: &str) -> Name {
    match name.split_once('.') {
        Some((section, key)) => (Some(section.to_owned()), key.to_owned()),
        None => (None, name.to_owned()),
    }
}

/// A server whose file is the annotated one, with `admin` as its admin, stopped.
pub async fn annotated(admin: &Client) -> Paths {
    let key = admin.identity.public_key().to_hex();
    let text = ANNOTATED
        .replace(&"a".repeat(64), &key)
        .replace("websocket_port = 9000", "websocket_port = 0")
        .replace("audio_port = 9001", "audio_port = 0")
        .replace("vocal.exemple.org:9443", "192.0.2.7:9443");
    // A new server gives its own identifiers.
    let lines = text.split_inclusive('\n');
    let text: String = lines.filter(|line| !line.starts_with("id = ")).collect();
    let paths = paths_apart();
    paths.write(&text);
    // The first startup of a test gives a right beside the server
    // (`common::open`), which the second one writes.
    for _ in 0..2 {
        start_mirrored(&paths).await.shutdown().await;
    }
    assert_eq!(options_of(&paths.read()), options_of(&text));
    paths
}

/// Last synchronized version.
pub fn synced(paths: &Paths) -> PathBuf {
    paths.data.join("disvoice.synced.toml")
}

/// As an older server leaves its data folder and its file, both being `text`.
pub fn left_by_an_older_server(paths: &Paths, text: &str) {
    paths.write(text);
    std::fs::write(synced(paths), text).expect("synchronized version");
}

/// Every option of a file, and its value.
pub fn options_of(text: &str) -> BTreeMap<Name, String> {
    let toml = Document::parse(text).expect("TOML");
    let mut found = BTreeMap::new();
    let mut add = |section: Option<&str>, table: &Table| {
        for (key, item) in table {
            if let Some(value) = item.as_value().filter(|_| key != "config_version") {
                let mut value = value.clone().decorated("", "").to_string();
                if key == "admins" {
                    // The database has its own order.
                    let keys = value.split(|sign: char| !sign.is_ascii_hexdigit());
                    let keys: BTreeSet<&str> = keys.filter(|key| key.len() == 64).collect();
                    value = format!("{keys:?}");
                }
                found.insert((section.map(str::to_owned), key.to_owned()), value);
            }
        }
    };
    add(None, toml.as_table());
    for (section, item) in toml.as_table() {
        if let Some(table) = item.as_table() {
            add(Some(section), table);
        }
    }
    found
}

/// `text` without the line of an option.
pub fn without(text: &str, (section, key): &Name) -> String {
    let toml = Document::parse(text).expect("TOML");
    let table = match section {
        Some(section) => toml.get(section).and_then(Item::as_table).expect("section"),
        None => toml.as_table(),
    };
    let (key, value) = table.get_key_value(key).expect("option");
    let start = key.span().expect("place").start;
    let start = text[..start].rfind('\n').map_or(0, |end| end + 1);
    let end = value.span().expect("place").end;
    let end = text[end..].find('\n').map_or(text.len(), |at| end + at + 1);
    format!("{}{}", &text[..start], &text[end..])
}

/// The lines added to `before`, but for the blank ones; fails if anything else
/// changed.
pub fn added_lines<'a>(before: &str, after: &'a str) -> Vec<&'a str> {
    let mut kept = before.split_inclusive('\n').peekable();
    let mut added = Vec::new();
    for line in after.split_inclusive('\n') {
        if kept.peek() == Some(&line) {
            kept.next();
        } else {
            added.push(line);
        }
    }
    added.retain(|line| !line.trim().is_empty());
    assert_eq!(kept.next(), None, "a line changed:\n{after}");
    added
}

/// What the logs say of the options added to the file of `paths`, each time.
pub fn told(paths: &Paths) -> Vec<String> {
    let start = format!(
        "options added to {}, as the server has them: ",
        paths.file.display()
    );
    let logs = logs();
    let lines = logs.lines().filter_map(|line| line.split_once(&start));
    lines.map(|(_, names)| names.to_owned()).collect()
}

/// Content of the file and of the last synchronized version, and when each was
/// written.
pub fn written(paths: &Paths) -> [(Vec<u8>, std::time::SystemTime); 2] {
    [paths.file.clone(), synced(paths)].map(|path| {
        let modified = std::fs::metadata(&path).and_then(|data| data.modified());
        (std::fs::read(&path).expect("file"), modified.expect("date"))
    })
}
