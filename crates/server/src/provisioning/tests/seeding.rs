//! First start: database initialized and file applied together, or
//! nothing at all.

use disvoice_protocol::{AdminToken, ServerName, Timestamp};
use toml_edit::{DocumentMut, Item, Table};

use super::*;
use crate::config::vocabulary as word;
use crate::config::{canonical, parse};
use crate::provisioning::{ProvisioningError, read_state, seed_and_apply};
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

/// Every setting of the file, each with another value than its default.
const EVERY_SETTING: &str = include_str!("../../../tests/every_setting.toml");

fn settings() -> InitialSettings {
    InitialSettings {
        name: ServerName::new("Neuf").unwrap(),
        password: None,
        admin_token: AdminToken::from_bytes([2; 16]),
        now: Timestamp(0),
    }
}

/// First start of `store` on this file.
fn start<S: Store>(store: &mut S, text: &str) -> Result<(), ProvisioningError> {
    let stamp = Stamp {
        now: Timestamp(0),
        author: None,
    };
    let target = parse(text).unwrap();
    seed_and_apply(store, &settings(), (&target, text), stamp).map(|_| ())
}

/// The smallest file, followed by `blocks`.
fn file(admin: PublicKey, blocks: &str) -> String {
    format!(
        "config_version = 3\nname = \"Neuf\"\nmax_users = 50\n\
         admins = [\"{}\"]\n[network]\nbind_address = \"127.0.0.1\"\n\
         websocket_port = 0\naudio_port = 0\n{STARTING_DEFAULTS}{blocks}",
        admin.to_hex()
    )
}

/// An identifier is unknown to a new database: the file is refused with its
/// line, and the database stays empty: the next start will start over from
/// the file.
fn refusal_leaves_the_base_empty<S: Store>(mut store: S) {
    let blocks = "[[channels]]\nid = 1\nname = \"accueil\"\ntype = \"text\"\n";
    let refused = start(&mut store, &file(admin(), blocks));
    let Err(ProvisioningError::Invalid { line, message }) = refused else {
        panic!("refusal expected: {refused:?}");
    };
    assert_eq!(line, Some(26));
    assert!(message.contains("identifiant de canal 1"), "{message}");
    assert!(!store.is_initialized().unwrap());
}

/// Without failure, the database is initialized and the file applied; a
/// second time, the already initialized database is refused, without writing anything.
fn success_seeds_and_applies<S: Store>(mut store: S) {
    start(&mut store, &file(admin(), "")).unwrap();
    assert!(store.is_initialized().unwrap());
    assert_eq!(store.admin_keys().unwrap(), [admin()]);
    assert!(start(&mut store, &file(other(), "")).is_err());
    assert_eq!(store.admin_keys().unwrap(), [admin()]);
}

/// Lines of the canonical form, without the identifiers given at the
/// creation.
fn without_ids(document: &crate::config::ConfigDocument) -> Vec<String> {
    let text = canonical(document);
    let lines = text.lines().filter(|line| !line.starts_with("id = "));
    lines.map(str::to_owned).collect()
}

/// F475: whatever the setting, old or new, the value of the file is the one
/// the new database holds.
fn every_setting_of_the_file_is_applied<S: Store>(mut store: S) {
    start(&mut store, EVERY_SETTING).unwrap();
    let state = read_state(&store, &network()).unwrap();
    let target = parse(EVERY_SETTING).unwrap();
    assert_eq!(without_ids(&state), without_ids(&target));
}

#[test]
fn seeding_is_all_or_nothing_in_memory() {
    refusal_leaves_the_base_empty(MemoryStore::default());
    success_seeds_and_applies(MemoryStore::default());
}

#[test]
fn seeding_is_all_or_nothing_in_sqlite() {
    refusal_leaves_the_base_empty(SqliteStore::open_in_memory().unwrap());
    success_seeds_and_applies(SqliteStore::open_in_memory().unwrap());
}

#[test]
fn every_setting_of_the_file_is_applied_in_memory() {
    every_setting_of_the_file_is_applied(MemoryStore::default());
}

#[test]
fn every_setting_of_the_file_is_applied_in_sqlite() {
    every_setting_of_the_file_is_applied(SqliteStore::open_in_memory().unwrap());
}

/// Each of `keys` is in `file`, with another value than in `new`; in a
/// section, each of its fields too.
fn assert_all_differ(place: &str, keys: &[&str], file: &Table, new: &Table) {
    for key in keys {
        let place = format!("{place}{key}");
        let set = file
            .get(key)
            .unwrap_or_else(|| panic!("{place} is missing from every_setting.toml"));
        let default = new.get(key);
        if let Item::Table(section) = set {
            let empty = Table::new();
            let default = default.and_then(Item::as_table).unwrap_or(&empty);
            let fields: Vec<&str> = section.iter().chain(default).map(|(key, _)| key).collect();
            assert_all_differ(&format!("{place}."), &fields, section, default);
        }
        let text = |item: &Item| item.to_string().trim().to_owned();
        assert_ne!(
            Some(text(set)),
            default.map(text),
            "{place} has its default value in every_setting.toml"
        );
    }
}

/// The file of the test above leaves out no setting, those added later
/// included: each allowed field is there, with another value than in a new
/// database. This test fails as long as a new field is not added to it.
#[test]
fn the_file_of_every_setting_leaves_none_out() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let smallest = "[[channels]]\nname = \"salon\"\ntype = \"voice\"\n";
    store
        .initialize(&settings(), &InitialLayout::default())
        .unwrap();
    let toml = |text: &str| text.parse::<DocumentMut>().unwrap().as_table().clone();
    let new = toml(&canonical(&read_state(&store, &network()).unwrap()));
    let file = toml(EVERY_SETTING);
    let settings = |keys: &[&'static str]| -> Vec<&'static str> {
        // The version never changes, the network is not stored.
        let kept = |key: &&'static str| ![word::CONFIG_VERSION, word::NETWORK].contains(key);
        keys.iter().copied().filter(kept).collect()
    };
    assert_all_differ("", &settings(word::ROOT_KEYS), &file, &new);
    let empty = Table::new();
    for (section, keys) in [
        (word::STORAGE, word::STORAGE_KEYS),
        (word::PROFILE, word::PROFILE_KEYS),
        (word::DIRECT_MESSAGES, word::DIRECT_MESSAGES_KEYS),
        (word::LINK_PREVIEWS, word::LINK_PREVIEWS_KEYS),
        (word::PLAYBACK, word::PLAYBACK_KEYS),
    ] {
        let table = |root: &Table| root.get(section).and_then(Item::as_table).cloned();
        let new = table(&new).unwrap_or(empty.clone());
        assert_all_differ(section, keys, &table(&file).unwrap(), &new);
    }
    let first = |root: &Table, key| root[key].as_array_of_tables().unwrap().get(0).cloned();
    let channel = toml(&canonical(&parse(&self::file(admin(), smallest)).unwrap()));
    let (set, new) = (
        first(&file, word::CHANNELS),
        first(&channel, word::CHANNELS),
    );
    // Both are voice channels, the only ones to have every field, and a new
    // element has no identifier.
    let keys = [&[word::NAME], word::SETTING_KEYS].concat();
    assert_all_differ("channels.", &keys, &set.unwrap(), &new.unwrap());
    let category = first(&file, word::CATEGORIES).unwrap();
    assert_all_differ("categories.", word::SETTING_KEYS, &category, &empty);
    let ban = first(&file, word::BANS).unwrap();
    assert_all_differ("bans.", word::BAN_KEYS, &ban, &empty);
}
