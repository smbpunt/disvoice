//! The frozen files (F632): what each published version provided, in
//! `tests/frozen/`. Once its stable version is out, a file never changes:
//! `scripts/release/check-frozen.sh` compares it with the tag.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use disvoice_client_core::{IDENTITY_FILE, Identity};
use toml_edit::{DocumentMut, Item, Table, Value};

use crate::common::Client;

/// A database in version 30, with one message in its channel and [`someone`] as
/// its admin. It never changes, whatever the migrations that come. Made once,
/// from one of version 31 whose migration was undone.
pub const VERSION_30: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/version_30.sqlite");

/// A frozen file, with its path as its name.
#[derive(Debug)]
pub struct Frozen {
    pub name: String,
    pub path: PathBuf,
}

/// Every frozen file with this ending, in order.
pub fn frozen(ending: &str) -> Vec<Frozen> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/frozen");
    let mut found = Vec::new();
    for version in std::fs::read_dir(folder).unwrap() {
        let version = version.unwrap().path();
        if !version.is_dir() {
            continue;
        }
        for file in std::fs::read_dir(version).unwrap() {
            let path = file.unwrap().path();
            let name = path.display().to_string();
            if name.ends_with(ending) {
                found.push(Frozen { name, path });
            }
        }
    }
    found.sort_by(|first, second| first.path.cmp(&second.path));
    found
}

impl Frozen {
    /// Its text, made to run in a test: `admin` takes the place of the first
    /// admin, and nothing listens outside of this machine. Git may have changed
    /// the ends of its lines.
    pub fn text(&self, admin: &Client, port: u16) -> String {
        let text = std::fs::read_to_string(&self.path).unwrap();
        let text = text.replace("\r\n", "\n");
        let key = admin.identity.public_key().to_hex();
        let text = text.replace("\nadmins = []", &format!("\nadmins = [\"{key}\"]"));
        let text = text.replace(&"a".repeat(64), &key);
        assert!(text.contains(&key), "{}: no admin", self.name);
        let lines = text.lines().map(|line| {
            let here = [
                ("bind_address", "\"127.0.0.1\"".to_owned()),
                ("websocket_port", port.to_string()),
                ("audio_port", "0".to_owned()),
            ];
            let key = line.split('=').next().unwrap().trim();
            match here.iter().find(|(name, _)| *name == key) {
                Some((key, value)) => {
                    let comment = line.find('#').map_or("", |at| &line[at..]);
                    format!("{key} = {value} {comment}\n")
                }
                None => format!("{line}\n"),
            }
        });
        lines.collect()
    }

    /// Format of the file: the first one said nothing.
    pub fn format(&self) -> i64 {
        let text = std::fs::read_to_string(&self.path).unwrap();
        let document: DocumentMut = text.parse().unwrap();
        let version = document.get("config_version").and_then(Item::as_integer);
        version.unwrap_or(1)
    }
}

/// Someone of the frozen databases. Their key is that of nobody, and known to
/// all: this byte, 32 times.
pub fn someone(byte: u8) -> Client {
    let dir = tempfile::tempdir().unwrap();
    let secret = hex::encode([byte; 32]);
    let file = format!("{{\"version\": 1, \"secret_key\": \"{secret}\"}}");
    std::fs::write(dir.path().join(IDENTITY_FILE), file).unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    Client { dir, identity }
}

/// Every setting of a file, by its place: `roles[1].name`.
pub fn settings(text: &str) -> BTreeMap<String, String> {
    let document: DocumentMut = text.parse().unwrap_or_else(|e| panic!("{e}:\n{text}"));
    let mut found = BTreeMap::new();
    collect(document.as_table(), "", &mut found);
    found
}

fn collect(table: &Table, at: &str, found: &mut BTreeMap<String, String>) {
    for (key, item) in table {
        let at = format!("{at}{key}");
        match item {
            Item::Value(value) => {
                found.insert(at, meaning(value));
            }
            Item::Table(table) => collect(table, &format!("{at}."), found),
            Item::ArrayOfTables(tables) => {
                for (rank, table) in tables.iter().enumerate() {
                    collect(table, &format!("{at}[{rank}]."), found);
                }
            }
            Item::None => {}
        }
    }
}

/// A value, however it is written. The order of a list says nothing.
fn meaning(value: &Value) -> String {
    match value {
        Value::String(text) => format!("{:?}", text.value()),
        Value::Integer(number) => number.value().to_string(),
        Value::Float(number) => number.value().to_string(),
        Value::Boolean(value) => value.value().to_string(),
        Value::Datetime(date) => date.value().to_string().replace(' ', "T"),
        Value::Array(values) => {
            let mut values: Vec<String> = values.iter().map(meaning).collect();
            values.sort();
            format!("[{}]", values.join(", "))
        }
        Value::InlineTable(table) => panic!("no inline table in these files: {table}"),
    }
}

/// Settings of `before` that `after` does not have, or has with another value.
pub fn lost(before: &BTreeMap<String, String>, after: &BTreeMap<String, String>) -> Vec<String> {
    let lost = before
        .iter()
        .filter(|(at, value)| after.get(*at) != Some(*value));
    lost.map(|(at, value)| format!("{at}: {value}, now {:?}", after.get(at)))
        .collect()
}

/// Lines of `before` that `after` does not have, in the same order, character for
/// character: comments, blank lines and the way each value is written.
pub fn lost_lines<'a>(before: &'a str, after: &str) -> Vec<&'a str> {
    let after: Vec<&str> = after.lines().collect();
    let mut from = 0;
    let mut lost = Vec::new();
    for line in before.lines() {
        match after[from..].iter().position(|found| *found == line) {
            Some(at) => from += at + 1,
            None => lost.push(line),
        }
    }
    lost
}
