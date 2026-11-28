//! Retouche du fichier : pour chaque sorte de changement, le fichier
//! retouché décrit l'état cible et garde les commentaires (F80).

use std::collections::HashSet;

use toml_edit::DocumentMut;

use super::super::diff::diff;
use super::super::patch::patch;
use super::{FIXTURE, KEY_C, assert_fully_commented, doc, edited};

/// Retouche `file` pour qu'il décrive `target`, et vérifie le résultat.
fn patched(file: &str, target: &str) -> String {
    let changes = diff(&doc(file), &doc(target));
    let mut toml: DocumentMut = file.parse().unwrap();
    patch(&mut toml, &changes).unwrap();
    let text = toml.to_string();
    assert_eq!(doc(&text), doc(target), "état cible attendu :\n{text}");
    assert_fully_commented(&text);
    text
}

/// Commentaires du fixture (lignes « # … » et fins de ligne).
fn comments(text: &str) -> HashSet<String> {
    text.lines()
        .filter_map(|line| line.find('#').map(|start| line[start..].trim().to_owned()))
        .collect()
}

/// Le fichier retouché garde tous les commentaires, sauf `lost`.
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

/// Chaque cas : le fichier retouché décrit la cible et garde ses commentaires.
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
        (
            "nom du serveur",
            edited("\"Mon serveur\"", "\"Autre\""),
            &[],
        ),
        ("maximum", edited("max_users = 50", "max_users = 80"), &[]),
        (
            "débit par défaut",
            edited("default_bitrate_kbps = 64", "default_bitrate_kbps = 96"),
            &[],
        ),
        (
            "réseau",
            edited("websocket_port = 7443", "websocket_port = 8443"),
            &[],
        ),
        (
            "admin ajouté",
            edited("\"]\n", &format!("\", \"{KEY_C}\"]\n")),
            &[],
        ),
        (
            "admin retiré",
            edited(&format!("[\"{}\"]", super::KEY_A), "[]"),
            &[],
        ),
        ("ban changé", edited("18:00:00Z", "19:00:00Z"), &[]),
        (
            "débannissement",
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
            "canal renommé",
            edited("name = \"Partie\"", "name = \"Tournoi\""),
            &[],
        ),
        (
            "canal modifié",
            edited("bitrate_kbps = 96", "bitrate_kbps = 128").replace(
                "audience = \"everyone\"    # ou \"admins\"",
                "audience = \"admins\"    # ou \"admins\"",
            ),
            &[],
        ),
        (
            "canal devenu texte",
            edited(
                "type = \"voice\"\n# Son débit.\nbitrate_kbps = 96",
                "type = \"text\"",
            ),
            &[],
        ),
        (
            "catégorie renommée",
            edited("name = \"Jeux\"", "name = \"Loisirs\""),
            &[],
        ),
        ("canal supprimé", edited(party, ""), &["# La partie."]),
        (
            "catégorie supprimée",
            edited(party, "").replace(games, ""),
            &["# La partie.", "# Les jeux."],
        ),
        (
            "canal déplacé ailleurs",
            edited(party, "").replace(
                "# Son débit.\nbitrate_kbps = 64\n",
                &format!("# Son débit.\nbitrate_kbps = 64\n{party}"),
            ),
            &[],
        ),
        (
            "catégories réordonnées",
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
        "le fichier retouché n'a pas les commentaires de la cible"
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
    let bare = "config_version = 2\n# n\nname = \"x\"\n# m\nmax_users = 1\n# d\ndefault_bitrate_kbps = 64\n\
                # r\n[network]\n# a\nbind_address = \"::\"\n# w\nwebsocket_port = 1\n# u\naudio_port = 2\n";
    let bare = format!("# Version.\n{bare}");
    let target = format!(
        "{bare}\n# x\n[[categories]]\n# x\nname = \"Neuve\"\n\n# x\n[[categories.channels]]\n# x\nname = \"salon\"\n# x\ntype = \"voice\"\n"
    );
    patched(&bare, &target);
}
