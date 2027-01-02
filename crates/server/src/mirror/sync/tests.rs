//! Mirror decisions, without file or database.

use disvoice_protocol::ChannelId;

use super::*;
use crate::channel_settings::fixtures::STARTING_DEFAULTS;
use crate::config::rebase;

const KEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// Synchronized file: one admin, #accueil (1) commented.
fn file(name: &str, port: u16, extra: &str) -> String {
    format!(
        "# Mon serveur.\nconfig_version = 3\n# Nom.\nname = \"Serveur\"\n# Max.\nmax_users = 10\n\
         # Admins.\nadmins = [\"{KEY}\"]\n\
         # Réseau.\n[network]\n# Adresse.\nbind_address = \"127.0.0.1\"\n\
         # Port.\nwebsocket_port = {port}\n# Audio.\naudio_port = 2\n{STARTING_DEFAULTS}\
         # L'accueil.\n[[channels]]\n# Id.\nid = 1\n# Nom.\nname = \"{name}\"\n\
         # Type.\ntype = \"text\"\n{extra}"
    )
}

fn synced(text: &str) -> Synced {
    Synced::read(text.to_owned()).unwrap()
}

fn settled(synced: Synced) -> Settled {
    Settled {
        disk: Some(synced.text.clone()),
        record: synced.into(),
        file: FileState::UpToDate,
    }
}

fn mirror() -> Mirror {
    Mirror::new(settled(synced(&file("accueil", 1, ""))))
}

fn apply(decision: FileDecision) -> FileChange {
    match decision {
        FileDecision::Apply(change) => change,
        other => panic!("application expected: {other:?}"),
    }
}

fn rejected(decision: FileDecision) -> InvalidConfig {
    match decision {
        FileDecision::Reject(error) => error,
        other => panic!("refusal expected: {other:?}"),
    }
}

#[test]
fn the_synced_version_itself_is_ignored() {
    assert_eq!(
        mirror().on_file(&file("accueil", 1, "")),
        FileDecision::Ignore
    );
}

#[test]
fn a_comment_only_edit_changes_nothing() {
    let text = file("accueil", 1, "# Une note de l'admin.\n");
    let change = apply(mirror().on_file(&text));
    assert!(change.changes.is_empty());
    assert!(!change.network_changed);
    assert_eq!(change.file.text, text);
}

#[test]
fn an_edit_is_the_difference_with_the_synced_version() {
    let change = apply(mirror().on_file(&file("bienvenue", 1, "")));
    assert_eq!(change.changes.len(), 1);
    assert!(matches!(
        &change.changes[0],
        Change::RenameChannel { to, .. } if to.as_str() == "bienvenue"
    ));
}

/// F82: clear error, with the line.
#[test]
fn an_invalid_file_is_rejected_with_its_line() {
    let broken = file("accueil", 1, "").replace("max_users = 10", "max_users = ");
    let error = rejected(mirror().on_file(&broken));
    assert_eq!(error.line, Some(6));
    assert!(error.to_string().starts_with("ligne 6 : "), "{error}");
    let unknown = file(
        "accueil",
        1,
        "[[channels]]\nid = 9\nname = \"x\"\ntype = \"text\"\n",
    );
    let error = rejected(mirror().on_file(&unknown));
    assert!(error.message.contains("identifiant de canal 9"), "{error}");
    assert_eq!(error.line, Some(68), "line of its « id = 9 »");
    let password = format!("password = \"x\"\n{}", file("accueil", 1, ""));
    let error = rejected(mirror().on_file(&password));
    assert!(error.message.contains("DISVOICE_INITIAL_PASSWORD"));
    let no_admin = file("accueil", 1, "").replace(&format!("\"{KEY}\""), "");
    assert!(
        rejected(mirror().on_file(&no_admin))
            .message
            .contains("dernier admin")
    );
}

/// F79: a network change is reported.
#[test]
fn a_network_edit_is_flagged() {
    let change = apply(mirror().on_file(&file("accueil", 7, "")));
    assert!(change.network_changed);
    assert!(matches!(change.changes[..], [Change::SetNetwork(_)]));
}

#[test]
fn base_changes_wait_while_the_file_is_rejected() {
    let mut mirror = mirror();
    assert_eq!(mirror.on_base_change(), BaseDecision::Rewrite);
    mirror.reject();
    assert_eq!(mirror.on_base_change(), BaseDecision::Wait);
    // Back to the synchronized version: what the clients changed in the
    // meantime must still be rewritten.
    let change = apply(mirror.on_file(&file("accueil", 1, "")));
    assert!(change.changes.is_empty());
    mirror.settle(settled(change.file));
    assert_eq!(mirror.on_base_change(), BaseDecision::Rewrite);
}

/// F629: a file that could not be written is tried again, unless it is refused,
/// where the admin has the last word, or can never be written.
#[test]
fn a_file_that_could_not_be_written_is_owed() {
    let owed = |kind: std::io::ErrorKind| {
        let mut settled = settled(synced(&file("accueil", 1, "")));
        settled.file = FileState::Refused(std::io::Error::from(kind).into());
        let mut mirror = Mirror::new(settled);
        assert!(mirror.refusal().is_some());
        assert_eq!(mirror.on_base_change(), BaseDecision::Rewrite);
        let owed = mirror.is_owed();
        mirror.reject();
        assert!(!mirror.is_owed());
        owed
    };
    assert!(!mirror().is_owed());
    assert!(owed(std::io::ErrorKind::PermissionDenied));
    assert!(owed(std::io::ErrorKind::ReadOnlyFilesystem));
    assert!(!owed(std::io::ErrorKind::ResourceBusy), "mounted alone");
}

/// F80: the identifier of a created channel is written, the comments stay.
#[test]
fn the_rewrite_writes_created_ids_and_keeps_comments() {
    let created = "# Mon nouveau canal.\n[[channels]]\nname = \"neuf\"\ntype = \"voice\"\n";
    let text = file("accueil", 1, created);
    let change = apply(mirror().on_file(&text));
    assert!(matches!(
        &change.changes[..],
        [Change::CreateChannel { channel, .. }] if channel.id.is_none()
    ));
    // After application, the database assigned identifier 2.
    let with_id = file(
        "accueil",
        1,
        "[[channels]]\nid = 2\nname = \"neuf\"\ntype = \"voice\"\n",
    );
    let state = synced(&with_id).document;
    let rewritten = rewrite(&change.file, &state).unwrap().unwrap();
    assert_eq!(rewritten.document, state);
    assert!(rewritten.text.contains("# Mon nouveau canal."));
    assert!(rewritten.text.contains("# Mon serveur."));
    assert!(rewritten.text.contains("id = 2"));
    assert_eq!(rewrite(&rewritten, &state).unwrap(), None);
}

/// A client creates a channel while the file is invalid; the
/// fixed file renames #accueil: both stay.
#[test]
fn a_client_change_made_while_the_file_was_invalid_survives() {
    let mut mirror = mirror();
    let invalid = file("accueil", 1, "").replace("type = \"text\"", "type = \"vidéo\"");
    let _ = rejected(mirror.on_file(&invalid));
    mirror.reject();
    let client = "[[channels]]\nid = 5\nname = \"client\"\ntype = \"text\"\n";
    let state = synced(&file("accueil", 1, client)).document;
    let change = apply(mirror.on_file(&file("bienvenue", 1, "")));
    let target = rebase(&state, &change.changes).unwrap();
    assert_eq!(target, synced(&file("bienvenue", 1, client)).document);
    let rewritten = rewrite(&change.file, &target).unwrap().unwrap();
    assert!(rewritten.text.contains("name = \"client\""));
    assert!(rewritten.text.contains("name = \"bienvenue\""));
    assert_eq!(
        target
            .channels()
            .iter()
            .filter_map(|c| c.id)
            .collect::<Vec<_>>(),
        [ChannelId::new(1).unwrap(), ChannelId::new(5).unwrap()]
    );
}

/// Without a known synchronized version, a new block of the file is not in the
/// database either: it is left there, once.
#[test]
fn a_block_that_the_state_does_not_have_is_not_written_twice() {
    let new = "[[channels]]\nname = \"neuf\"\ntype = \"voice\"\n";
    let read = synced(&file("accueil", 1, new));
    assert_eq!(rewrite(&read, &read.document).unwrap(), None);
    let state = synced(&file("bienvenue", 1, "")).document;
    let rewritten = rewrite(&read, &state).unwrap().unwrap();
    assert_eq!(rewritten.text.matches("name = \"neuf\"").count(), 1);
}

/// The file disappears while its last content is refused: it is to be written.
#[test]
fn a_file_that_disappeared_is_owed() {
    let mut mirror = mirror();
    mirror.reject();
    mirror.file_gone();
    assert_eq!(mirror.disk(), None);
    assert!(mirror.is_owed());
}
