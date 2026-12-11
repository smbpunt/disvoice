//! Plan: plain text (F88), deletions, last admin.

use super::super::plan::{Plan, PlanError};
use super::{Counts, FIXTURE, KEY_A, KEY_C, channel_id, doc, edited};

fn plan(target: &str, counts: &Counts) -> Result<Plan, PlanError> {
    Plan::new(&doc(FIXTURE), &doc(target), counts)
}

#[test]
fn deletion_text_counts_the_lost_messages() {
    let general = "# Le salon général.\n[[categories.channels]]\n# Son id.\nid = 2\n# Son nom.\nname = \"général\"\n# Son type.\ntype = \"text\"\n\n";
    let mut counts = Counts::default();
    counts.0.insert(channel_id(2), 340);
    let plan = plan(&edited(general, ""), &counts).unwrap();
    assert_eq!(plan.lines(), ["supprime #général et ses 340 messages"]);
    assert_eq!(plan.text(), "- supprime #général et ses 340 messages");
    assert!(plan.has_deletions());

    counts.0.insert(channel_id(2), 1);
    let plan = super::super::plan::Plan::new(&doc(FIXTURE), &doc(&edited(general, "")), &counts);
    assert_eq!(plan.unwrap().lines(), ["supprime #général et son message"]);
}

#[test]
fn plan_describes_each_change_in_plain_words() {
    let target = edited("name = \"Mon serveur\"", "name = \"Nouveau\"")
        .replace("name = \"Partie\"", "name = \"Tournoi\"")
        .replace("bitrate_kbps = 96", "bitrate_kbps = 128")
        .replace(
            &format!("[\"{KEY_A}\"]"),
            &format!("[\"{KEY_A}\", \"{KEY_C}\"]"),
        )
        .replace("websocket_port = 7443", "websocket_port = 8443");
    let plan = plan(&target, &Counts::default()).unwrap();
    assert_eq!(
        plan.lines(),
        [
            "renomme le serveur « Mon serveur » en « Nouveau »",
            "modifie le réseau, pris en compte au prochain redémarrage seulement",
            "ajoute l'admin cccc…cccc",
            "renomme #Partie en #Tournoi, historique conservé",
            "modifie #Tournoi : débit 96 → 128 kbit/s",
        ]
    );
    assert!(!plan.has_deletions());
    assert_eq!(plan.changes().len(), 5);
}

#[test]
fn empty_plan_says_so() {
    let plan = plan(FIXTURE, &Counts::default()).unwrap();
    assert!(plan.changes().is_empty());
    assert_eq!(plan.text(), "aucun changement");
}

#[test]
fn removing_the_last_admin_is_refused() {
    let target = edited(&format!("[\"{KEY_A}\"]"), "[]");
    assert_eq!(
        plan(&target, &Counts::default()),
        Err(PlanError::LastAdminRemoved)
    );
    let replaced = edited(KEY_A, KEY_C);
    assert!(
        plan(&replaced, &Counts::default()).is_ok(),
        "remplacer le dernier admin reste permis"
    );
    let no_admin = edited(&format!("[\"{KEY_A}\"]"), "[]");
    let still_none = Plan::new(&doc(&no_admin), &doc(&no_admin), &Counts::default());
    assert!(
        still_none.is_ok(),
        "a server without admin (token) is not blocked"
    );
}

#[test]
fn changing_the_type_of_an_existing_channel_is_refused() {
    let target = edited(
        "type = \"voice\"\n# Son débit.\nbitrate_kbps = 96",
        "type = \"text\"",
    );
    assert_eq!(
        plan(&target, &Counts::default()),
        Err(PlanError::ChannelTypeChanged(channel_id(4)))
    );
}

/// F258: a shortened retention that removes something right away is a
/// deletion; one that removes nothing is not.
#[test]
fn a_shortened_retention_that_removes_is_a_deletion() {
    let target = edited(
        "files = \"everyone\"       # ou \"admins\", \"nobody\"",
        "files = \"everyone\"\nkeep_messages = 30\nkeep_files = 7",
    );
    let quiet = plan(&target, &Counts::default()).unwrap();
    assert_eq!(
        quiet.lines(),
        ["modifie #accueil : messages gardés 30 jours, fichiers gardés 7 jours"]
    );
    assert!(!quiet.has_deletions());
    let mut counts = Counts::default();
    let cut = disvoice_protocol::CleanupCount {
        messages: 1240,
        files: 85,
        bytes: 9,
    };
    counts.1.insert(channel_id(1), cut);
    let cutting = plan(&target, &counts).unwrap();
    assert_eq!(
        cutting.lines(),
        [
            "modifie #accueil : messages gardés 30 jours, fichiers gardés 7 jours : \
             supprime 1240 messages et 85 fichiers"
        ]
    );
    assert!(cutting.has_deletions());
    assert_eq!(cutting.losses(), [true]);
}

/// F259: the `[storage]` section is a setting like the others.
#[test]
fn storage_limits_are_planned() {
    let target = format!("{FIXTURE}\n[storage]\nmax_file_mb = 20\ntotal_quota_mb = 0.5\n");
    let plan = plan(&target, &Counts::default()).unwrap();
    assert_eq!(
        plan.lines(),
        [
            "modifie le stockage : taille maximale d'un fichier 10 Mio → 20 Mio, quota total aucun → 0.5 Mio"
        ]
    );
    assert!(!plan.has_deletions());
}
