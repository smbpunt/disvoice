//! Décisions du miroir, sans fichier ni base.

use disvoice_protocol::ChannelId;

use super::*;
use crate::config::rebase;

const KEY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// Fichier synchronisé : un admin, #accueil (1) commenté.
fn file(name: &str, port: u16, extra: &str) -> String {
    format!(
        "# Mon serveur.\nconfig_version = 2\n# Nom.\nname = \"Serveur\"\n# Max.\nmax_users = 10\n\
         # Débit.\ndefault_bitrate_kbps = 64\n# Admins.\nadmins = [\"{KEY}\"]\n\
         # Réseau.\n[network]\n# Adresse.\nbind_address = \"127.0.0.1\"\n\
         # Port.\nwebsocket_port = {port}\n# Audio.\naudio_port = 2\n\
         # L'accueil.\n[[channels]]\n# Id.\nid = 1\n# Nom.\nname = \"{name}\"\n\
         # Type.\ntype = \"text\"\n{extra}"
    )
}

fn synced(text: &str) -> Synced {
    Synced::read(text.to_owned()).unwrap()
}

fn mirror() -> Mirror {
    Mirror::new(synced(&file("accueil", 1, "")))
}

fn apply(decision: FileDecision) -> FileChange {
    match decision {
        FileDecision::Apply(change) => change,
        other => panic!("application attendue : {other:?}"),
    }
}

fn rejected(decision: FileDecision) -> InvalidConfig {
    match decision {
        FileDecision::Reject(error) => error,
        other => panic!("refus attendu : {other:?}"),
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

/// F82 : erreur claire, avec la ligne.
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
    assert_eq!(error.line, Some(28), "ligne de son « id = 9 »");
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

/// F79 : un changement de réseau est signalé.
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
    // Revenu à la version synchronisée : il faut quand même réécrire ce
    // que les clients ont changé entre-temps.
    let change = apply(mirror.on_file(&file("accueil", 1, "")));
    assert!(change.changes.is_empty());
    mirror.settle(change.file);
    assert_eq!(mirror.on_base_change(), BaseDecision::Rewrite);
}

/// F80 : l'identifiant d'un canal créé est écrit, les commentaires restent.
#[test]
fn the_rewrite_writes_created_ids_and_keeps_comments() {
    let created = "# Mon nouveau canal.\n[[channels]]\nname = \"neuf\"\ntype = \"voice\"\n";
    let text = file("accueil", 1, created);
    let change = apply(mirror().on_file(&text));
    assert!(matches!(
        &change.changes[..],
        [Change::CreateChannel { channel, .. }] if channel.id.is_none()
    ));
    // Après application, la base a attribué l'identifiant 2.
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

/// Un client crée un canal pendant que le fichier est invalide ; le
/// fichier corrigé renomme #accueil : les deux restent.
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
