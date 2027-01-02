//! Startup decision: the four cases of the spec and their variants,
//! without file or database.

use super::*;
use crate::channel_settings::fixtures::STARTING_DEFAULTS;
use crate::config::Change;
use crate::mirror::identity::Ids;

const KEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn v3(port: u16, blocks: &str) -> String {
    format!(
        "config_version = 3\nname = \"Serveur\"\nmax_users = 10\n\
         admins = [\"{KEY}\"]\n[network]\nbind_address = \"127.0.0.1\"\n\
         websocket_port = {port}\naudio_port = 2\n{STARTING_DEFAULTS}{blocks}"
    )
}

const ACCUEIL: &str = "[[channels]]\nid = 1\nname = \"accueil\"\ntype = \"text\"\n";

fn v1() -> String {
    format!(
        "name = \"Ancien\"\npassword = \"secret\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         admins = [\"{KEY}\"]\n[network]\nbind_address = \"127.0.0.1\"\n\
         websocket_port = 9000\naudio_port = 9001\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n"
    )
}

fn synced(text: &str) -> Synced {
    Synced::read(text.to_owned()).unwrap()
}

fn present(text: &str) -> OnDisk {
    OnDisk::Present(text.to_owned())
}

#[test]
fn empty_base_without_file_starts_from_the_default_file() {
    let decision = decide(Base::Empty, OnDisk::Absent, None).unwrap();
    let Startup::Seed {
        file,
        write_default,
    } = decision
    else {
        panic!("seeding expected: {decision:?}");
    };
    assert!(write_default);
    assert_eq!(file.text, DEFAULT_CONFIG);
    let document = &file.document;
    let inside = document.categories().iter().map(|c| c.channels.len());
    assert_eq!(document.channels().len() + inside.sum::<usize>(), 4);
}

/// Empty database: the database is created from the file; a synchronized version that
/// lingers in the data folder is ignored.
#[test]
fn empty_base_is_created_from_the_file() {
    let text = v3(1, "[[channels]]\nname = \"accueil\"\ntype = \"text\"\n");
    let decision = decide(Base::Empty, present(&text), Some(synced(&v3(5, "")).into())).unwrap();
    let Startup::Seed {
        file,
        write_default,
    } = decision
    else {
        panic!("seeding expected: {decision:?}");
    };
    assert!(!write_default);
    assert_eq!(file.text, text);
    assert_eq!(file.document, synced(&text).document);
}

/// Fourth case: V1 file on an empty database, startup refused.
#[test]
fn empty_base_refuses_a_legacy_file() {
    let error = decide(Base::Empty, present(&v1()), None).unwrap_err();
    assert_eq!(error, StartupError::LegacyOnEmptyBase);
    assert!(error.to_string().contains("config_version = 3"));
}

#[test]
fn empty_base_refuses_an_invalid_file() {
    let error = decide(Base::Empty, present("config_version = 3\nname = "), None).unwrap_err();
    assert!(matches!(error, StartupError::InvalidFile(_)));
}

/// File absent on an existing database: written from the database, with the
/// network of the last synchronized version, otherwise the default one.
#[test]
fn missing_file_is_written_from_the_base() {
    let decision = decide(
        Base::Existing,
        OnDisk::Absent,
        Some(synced(&v3(5, "")).into()),
    )
    .unwrap();
    assert!(matches!(decision, Startup::WriteFromBase(network, _) if network.websocket_port == 5));
    let decision = decide(Base::Existing, OnDisk::Absent, None).unwrap();
    assert!(
        matches!(decision, Startup::WriteFromBase(network, _) if network.websocket_port == 7443)
    );
}

/// V1 file on an existing database: set aside, network and admins
/// kept.
#[test]
fn legacy_file_on_an_existing_base_is_replaced() {
    let decision = decide(Base::Existing, present(&v1()), None).unwrap();
    let Startup::ReplaceLegacy(file) = decision else {
        panic!("replacement expected: {decision:?}");
    };
    assert_eq!(file.network.websocket_port, 9000);
    assert_eq!(file.admins.len(), 1);
}

/// The file of a server in `0.15`, of the previous version: set aside, never
/// read as invalid, which a server without its last synchronized version would
/// not survive; that version, of the same age, is not one either.
#[test]
fn a_file_of_the_previous_version_is_replaced() {
    let text = v3(9000, ACCUEIL).replace(STARTING_DEFAULTS, "");
    let text = text.replace(
        "config_version = 3\n",
        "config_version = 2\ndefault_bitrate_kbps = 64\n",
    );
    let text = text.replace(
        "type = \"text\"\n",
        "type = \"text\"\naudience = \"admins\"\n",
    );
    assert!(Synced::read(text.clone()).is_err());
    let decision = decide(Base::Existing, present(&text), None).unwrap();
    let Startup::ReplaceLegacy(file) = decision else {
        panic!("replacement expected: {decision:?}");
    };
    assert_eq!((file.version, file.network.websocket_port), (2, 9000));
    assert_eq!(file.admins, [], "those of the database stay");
    let error = decide(Base::Empty, present(&text), None).unwrap_err();
    assert_eq!(error, StartupError::LegacyOnEmptyBase);
}

#[test]
fn unchanged_file_needs_no_application() {
    let text = v3(1, ACCUEIL);
    let decision = decide(Base::Existing, present(&text), Some(synced(&text).into())).unwrap();
    assert_eq!(
        decision,
        Startup::Sync {
            synced: synced(&text).into(),
            change: None
        }
    );
}

/// A file modified during the shutdown: its difference with the last
/// synchronized version is applied at startup.
#[test]
fn file_edited_while_stopped_is_applied() {
    let before = v3(1, ACCUEIL);
    let after = v3(1, &ACCUEIL.replace("accueil", "bienvenue"));
    let decision = decide(
        Base::Existing,
        present(&after),
        Some(synced(&before).into()),
    )
    .unwrap();
    let Startup::Sync {
        change: Some(change),
        ..
    } = decision
    else {
        panic!("synchronization expected: {decision:?}");
    };
    assert!(matches!(change.changes[..], [Change::RenameChannel { .. }]));
}

/// F629: the identifier of #accueil could not be written into the file. The
/// same file changes nothing, whatever its comments became.
#[test]
fn a_file_without_the_identifiers_it_should_have_is_unchanged() {
    let known = synced(&v3(1, ACCUEIL));
    let record = Record {
        unwritten: Ids::of(&known.document),
        ..Record::from(known)
    };
    let text = v3(1, &ACCUEIL.replace("id = 1\n", "# Une note.\n"));
    let decision = decide(Base::Existing, present(&text), Some(record)).unwrap();
    let Startup::Sync {
        change: Some(change),
        ..
    } = decision
    else {
        panic!("synchronization expected: {decision:?}");
    };
    assert_eq!(change.changes, []);
    assert_eq!(change.file.text, text);
}

#[test]
fn without_synced_version_the_base_wins() {
    let text = v3(1, ACCUEIL);
    let decision = decide(Base::Existing, present(&text), None).unwrap();
    assert_eq!(decision, Startup::Adopt(synced(&text)));
}

#[test]
fn invalid_file_on_an_existing_base_is_kept_and_reported() {
    let good = Record::from(synced(&v3(1, ACCUEIL)));
    let broken = v3(1, ACCUEIL).replace("type = \"text\"", "type = 3");
    let decision = decide(Base::Existing, present(&broken), Some(good.clone())).unwrap();
    let Startup::KeepInvalid { synced, error } = decision else {
        panic!("kept file expected: {decision:?}");
    };
    assert_eq!(synced, good);
    assert_eq!(error.line, Some(54));
    let unknown = v3(1, &ACCUEIL.replace("id = 1", "id = 4"));
    let decision = decide(Base::Existing, present(&unknown), Some(good)).unwrap();
    assert!(matches!(decision, Startup::KeepInvalid { .. }));
    let error = decide(Base::Existing, present(&broken), None).unwrap_err();
    assert!(matches!(error, StartupError::InvalidWithoutSynced(_)));
}
