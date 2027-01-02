//! Patching of the file: for each kind of change, the patched file
//! describes the target state and keeps the comments (F80).

use std::collections::HashSet;

use toml_edit::DocumentMut;

use super::super::diff::diff;
use super::super::patch::patch;
use super::{FIXTURE, KEY_C, assert_fully_commented, doc, edited};

/// Patches `file` so that it describes `target`, and checks the result.
fn patched(file: &str, target: &str) -> String {
    let changes = diff(&doc(file), &doc(target));
    let mut toml: DocumentMut = file.parse().unwrap();
    patch(&mut toml, &changes).unwrap();
    let text = toml.to_string();
    assert_eq!(doc(&text), doc(target), "expected target state:\n{text}");
    assert_fully_commented(&text);
    text
}

/// Fixture comments ("# …" lines and end-of-line comments).
fn comments(text: &str) -> HashSet<String> {
    text.lines()
        .filter_map(|line| line.find('#').map(|start| line[start..].trim().to_owned()))
        .collect()
}

/// The patched file keeps all the comments, except `lost`.
fn assert_comments_kept(result: &str, lost: &[&str]) {
    let kept = comments(result);
    for comment in comments(FIXTURE) {
        if !lost.contains(&comment.as_str()) {
            assert!(
                kept.contains(&comment),
                "commentaire perdu : {comment}\n{result}"
            );
        }
    }
}

type Case<'a> = (&'a str, String, &'a [&'a str]);

/// Each case: the patched file describes the target and keeps its comments.
fn check_cases(cases: Vec<Case>) {
    for (label, target, lost) in cases {
        let result = patched(FIXTURE, &target);
        assert_comments_kept(&result, lost);
        assert!(result.contains("# Mes notes sur ce serveur."), "{label}");
    }
}

#[test]
fn setting_changes_keep_comments() {
    check_cases(vec![
        ("server name", edited("\"Mon serveur\"", "\"Autre\""), &[]),
        ("maximum", edited("max_users = 50", "max_users = 80"), &[]),
        (
            "default bitrate",
            edited(
                "# Le débit.\nbitrate_kbps = 64",
                "# Le débit.\nbitrate_kbps = 96",
            ),
            &[],
        ),
        (
            "network",
            edited("websocket_port = 7443", "websocket_port = 8443"),
            &[],
        ),
        (
            "admin added",
            edited("\"]\n", &format!("\", \"{KEY_C}\"]\n")),
            &[],
        ),
        (
            "admin removed",
            edited(&format!("[\"{}\"]", super::KEY_A), "[]"),
            &[],
        ),
        ("ban changed", edited("18:00:00Z", "19:00:00Z"), &[]),
        (
            "unban",
            edited(
                "# Un fâcheux.\n[[bans]]\n# Sa clé.\npublic_key = \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"\n# Jusqu'à quand.\nexpires = 2026-12-05T18:00:00Z   # absent : définitif\n",
                "",
            ),
            &[
                "# Un fâcheux.",
                "# Sa clé.",
                "# Jusqu'à quand.",
                "# absent : définitif",
            ],
        ),
    ]);
}

#[test]
fn layout_changes_keep_comments() {
    let party = "\n# La partie.\n[[categories.channels]]\n# Son id.\nid = 4\n# Son nom.\nname = \"Partie\"\n# Son type.\ntype = \"voice\"\n# Son débit.\nbitrate_kbps = 96\n";
    let games = "# Les jeux.\n[[categories]]\n# Son id.\nid = 2\n# Son nom.\nname = \"Jeux\"\n";
    check_cases(vec![
        (
            "channel renamed",
            edited("name = \"Partie\"", "name = \"Tournoi\""),
            &[],
        ),
        (
            "channel modified",
            edited("bitrate_kbps = 96", "bitrate_kbps = 128").replace(
                "view = [\"Tout le monde\"]    # ou []",
                "view = []    # ou []",
            ),
            &[],
        ),
        (
            "channel became text",
            edited(
                "type = \"voice\"\n# Son débit.\nbitrate_kbps = 96",
                "type = \"text\"",
            ),
            &[],
        ),
        (
            "category renamed",
            edited("name = \"Jeux\"", "name = \"Loisirs\""),
            &[],
        ),
        ("channel deleted", edited(party, ""), &["# La partie."]),
        (
            "category deleted",
            edited(party, "").replace(games, ""),
            &["# La partie.", "# Les jeux."],
        ),
        (
            "channel moved elsewhere",
            edited(party, "").replace(
                "# Son débit.\nbitrate_kbps = 64\n",
                &format!("# Son débit.\nbitrate_kbps = 64\n{party}"),
            ),
            &[],
        ),
        (
            "categories reordered",
            edited(party, "").replace(games, "").replace(
                "# La catégorie générale.",
                &format!("{games}{party}\n# La catégorie générale."),
            ),
            &[],
        ),
    ]);
}

#[test]
fn ban_and_admin_additions_are_written() {
    let target = edited(
        "# L'accueil.",
        &format!("# Autre.\n[[bans]]\n# Clé.\npublic_key = \"{KEY_C}\"\n\n# L'accueil."),
    );
    let result = patched(FIXTURE, &target);
    assert!(result.contains(KEY_C));
    assert_comments_kept(&result, &[]);
}

#[test]
fn added_blocks_are_commented() {
    let target = format!(
        "{FIXTURE}\n# x\n[[channels]]\n# x\nid = 7\n# x\nname = \"annonces\"\n# x\ntype = \"text\"\n\
         \n# x\n[[categories]]\n# x\nid = 9\n# x\nname = \"Archives\"\n\
         \n# x\n[[categories.channels]]\n# x\nid = 8\n# x\nname = \"vieux\"\n# x\ntype = \"voice\"\n"
    );
    let result = patched(FIXTURE, &target);
    assert!(result.contains("# Canal hors catégorie."), "{result}");
    assert!(result.contains("# Catégorie de canaux."), "{result}");
    assert!(
        result.contains("# Identifiant écrit par le serveur"),
        "{result}"
    );
    assert!(
        !result.contains("# x"),
        "the patched file lacks the comments of the target"
    );
    assert_comments_kept(&result, &[]);
}

#[test]
fn identifier_is_written_into_the_block_created_from_the_file() {
    let pending = format!(
        "{FIXTURE}\n# Mon nouveau canal, à moi.\n[[categories.channels]]\n# Le nom que j'ai choisi.\nname = \"nouveau\"\n# Texte.\ntype = \"text\"\n"
    );
    let state = pending.replace("name = \"nouveau\"", "id = 9\n# x\nname = \"nouveau\"");
    let result = patched(&pending, &state);
    assert!(result.contains("# Mon nouveau canal, à moi."), "{result}");
    assert!(result.contains("# Le nom que j'ai choisi."), "{result}");
    assert_eq!(result.matches("name = \"nouveau\"").count(), 1, "{result}");
    let id_line = result.find("id = 9").unwrap();
    assert!(id_line > result.find("# Mon nouveau canal").unwrap());
}

#[test]
fn reordering_moves_the_blocks_with_their_comments() {
    let general = "# Le salon général.\n[[categories.channels]]\n# Son id.\nid = 2\n# Son nom.\nname = \"général\"\n# Son type.\ntype = \"text\"\n\n";
    let target = edited(general, "").replace("# Les jeux.", &format!("{general}# Les jeux."));
    let result = patched(FIXTURE, &target);
    let vocal = result.find("name = \"Salon vocal\"").unwrap();
    let general_comment = result.find("# Le salon général.").unwrap();
    assert!(vocal < general_comment, "{result}");
    assert!(general_comment < result.find("name = \"général\"").unwrap());
}

#[test]
fn file_without_sections_receives_them() {
    // The sections that are not required: those of `[defaults]` and the network
    // stay.
    let start = FIXTURE.find("# Un fâcheux.").unwrap();
    let bare = &FIXTURE[..start];
    let target = format!(
        "{bare}\n# x\n[[categories]]\n# x\nname = \"Neuve\"\n\n# x\n[[categories.channels]]\n# x\nname = \"salon\"\n# x\ntype = \"voice\"\n"
    );
    patched(bare, &target);
}

/// F258, F259: retention of a channel and `[storage]` are written into the
/// file, commented, and read back; a quota removed loses its line.
#[test]
fn storage_and_retention_are_written() {
    let target = edited(
        "send_files = [\"Raid\"]       # ou []",
        "send_files = [\"Raid\"]\n# r\nkeep_files = 7\n# r\nkeep_messages = \"forever\"",
    );
    let with_storage =
        format!("{target}\n# s\n[storage]\n# m\nmax_file_mb = 20\n# t\ntotal_quota_mb = 0.5\n");
    let result = patched(FIXTURE, &with_storage);
    assert!(result.contains("keep_files = 7"), "{result}");
    assert!(result.contains("total_quota_mb = 0.5"), "{result}");
    let without_quota = with_storage.replace("# t\ntotal_quota_mb = 0.5\n", "");
    let result = patched(&result, &without_quota);
    let quota = |line: &str| line.starts_with("total_quota_mb") || line == "# t";
    assert!(!result.lines().any(quota), "{result}");
    // A file without `[storage]` receives it, commented.
    let limits = format!("{FIXTURE}\n# s\n[storage]\n# m\nmax_file_mb = 1.5\n");
    let result = patched(FIXTURE, &limits);
    assert!(result.contains("max_file_mb = 1.5"), "{result}");
}
