//! Décision de démarrage : les quatre cas de la spec et leurs variantes,
//! sans fichier ni base.

use super::*;
use crate::config::Change;

const KEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn v2(port: u16, blocks: &str) -> String {
    format!(
        "config_version = 2\nname = \"Serveur\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         admins = [\"{KEY}\"]\n[network]\nbind_address = \"127.0.0.1\"\n\
         websocket_port = {port}\naudio_port = 2\n{blocks}"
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
        change,
        write_default,
    } = decision
    else {
        panic!("amorçage attendu : {decision:?}");
    };
    assert!(write_default);
    assert_eq!(change.file.text, DEFAULT_CONFIG);
    let created = change
        .changes
        .iter()
        .filter(|change| matches!(change, Change::CreateChannel { .. }))
        .count();
    assert_eq!(created, 4);
}

/// Base vide : la base est créée depuis le fichier ; une synchronisée qui
/// traînerait dans le dossier de données est ignorée.
#[test]
fn empty_base_is_created_from_the_file() {
    let text = v2(1, "[[channels]]\nname = \"accueil\"\ntype = \"text\"\n");
    let decision = decide(Base::Empty, present(&text), Some(synced(&v2(5, "")))).unwrap();
    let Startup::Seed {
        change,
        write_default,
    } = decision
    else {
        panic!("amorçage attendu : {decision:?}");
    };
    assert!(!write_default);
    assert_eq!(change.file.text, text);
    assert!(change.changes.contains(&Change::AddAdmin(
        disvoice_protocol::PublicKey::from_hex(KEY).unwrap()
    )));
}

#[test]
fn empty_base_refuses_ids_it_does_not_know() {
    let error = decide(Base::Empty, present(&v2(1, ACCUEIL)), None).unwrap_err();
    let StartupError::InvalidOnEmptyBase(error) = error else {
        panic!("refus attendu : {error:?}");
    };
    assert!(error.message.contains("identifiant de canal 1"), "{error}");
    assert!(error.line.is_some());
}

/// Quatrième cas : fichier V1 sur une base vide, démarrage refusé.
#[test]
fn empty_base_refuses_a_legacy_file() {
    let error = decide(Base::Empty, present(&v1()), None).unwrap_err();
    assert_eq!(error, StartupError::LegacyOnEmptyBase);
    assert!(error.to_string().contains("config_version = 2"));
}

#[test]
fn empty_base_refuses_an_invalid_file() {
    let error = decide(Base::Empty, present("config_version = 2\nname = "), None).unwrap_err();
    assert!(matches!(error, StartupError::InvalidOnEmptyBase(_)));
}

/// Fichier absent sur une base existante : écrit depuis la base, avec le
/// réseau de la dernière version synchronisée, sinon celui par défaut.
#[test]
fn missing_file_is_written_from_the_base() {
    let decision = decide(Base::Existing, OnDisk::Absent, Some(synced(&v2(5, "")))).unwrap();
    assert!(matches!(decision, Startup::WriteFromBase(network) if network.websocket_port == 5));
    let decision = decide(Base::Existing, OnDisk::Absent, None).unwrap();
    assert!(matches!(decision, Startup::WriteFromBase(network) if network.websocket_port == 7443));
}

/// Fichier V1 sur une base existante : mis de côté, réseau et admins
/// gardés.
#[test]
fn legacy_file_on_an_existing_base_is_replaced() {
    let decision = decide(Base::Existing, present(&v1()), None).unwrap();
    let Startup::ReplaceLegacy(file) = decision else {
        panic!("remplacement attendu : {decision:?}");
    };
    assert_eq!(file.network.websocket_port, 9000);
    assert_eq!(file.admins.len(), 1);
}

#[test]
fn unchanged_file_needs_no_application() {
    let text = v2(1, ACCUEIL);
    let decision = decide(Base::Existing, present(&text), Some(synced(&text))).unwrap();
    assert_eq!(
        decision,
        Startup::Sync {
            synced: synced(&text),
            change: None
        }
    );
}

/// Un fichier modifié pendant l'arrêt : sa différence avec la dernière
/// version synchronisée est appliquée au démarrage.
#[test]
fn file_edited_while_stopped_is_applied() {
    let before = v2(1, ACCUEIL);
    let after = v2(1, &ACCUEIL.replace("accueil", "bienvenue"));
    let decision = decide(Base::Existing, present(&after), Some(synced(&before))).unwrap();
    let Startup::Sync {
        change: Some(change),
        ..
    } = decision
    else {
        panic!("synchronisation attendue : {decision:?}");
    };
    assert!(matches!(change.changes[..], [Change::RenameChannel { .. }]));
}

#[test]
fn without_synced_version_the_base_wins() {
    let text = v2(1, ACCUEIL);
    let decision = decide(Base::Existing, present(&text), None).unwrap();
    assert_eq!(decision, Startup::Adopt(synced(&text)));
}

#[test]
fn invalid_file_on_an_existing_base_is_kept_and_reported() {
    let good = synced(&v2(1, ACCUEIL));
    let broken = v2(1, ACCUEIL).replace("type = \"text\"", "type = 3");
    let decision = decide(Base::Existing, present(&broken), Some(good.clone())).unwrap();
    let Startup::KeepInvalid { synced, error } = decision else {
        panic!("fichier gardé attendu : {decision:?}");
    };
    assert_eq!(synced, good);
    assert_eq!(error.line, Some(13));
    let unknown = v2(1, &ACCUEIL.replace("id = 1", "id = 4"));
    let decision = decide(Base::Existing, present(&unknown), Some(good)).unwrap();
    assert!(matches!(decision, Startup::KeepInvalid { .. }));
    let error = decide(Base::Existing, present(&broken), None).unwrap_err();
    assert!(matches!(error, StartupError::InvalidWithoutSynced(_)));
}
