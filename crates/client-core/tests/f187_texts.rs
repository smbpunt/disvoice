//! F187 : tout texte de l'interface vient des catalogues de traduction.
//! Le test lit les sources du client graphique (`crates/client/src`) et
//! du modèle de l'application (`client-core/src/app`), hors tests et hors
//! catalogues (`i18n/`, qui n'est pas sous ces dossiers), et échoue sur
//! chaque littéral affichable écrit ailleurs. Il tourne dans
//! `client-core` pour passer aussi sur la CI Linux, qui ne construit pas
//! le client graphique.

mod f187;

use std::path::{Path, PathBuf};

use f187::lexer::{Token, tokens};
use f187::rules::Place;
use f187::{Finding, findings, rules, rust_files};

/// Dossiers lus, depuis ce crate.
fn scanned_dirs() -> [PathBuf; 2] {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    [root.join("../client/src"), root.join("src/app")]
}

#[test]
fn interface_texts_come_from_the_catalogs() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let workspace = workspace.canonicalize().unwrap();
    let mut read = 0;
    let mut report = Vec::new();
    for dir in scanned_dirs() {
        for file in rust_files(&dir.canonicalize().unwrap()) {
            let source = std::fs::read_to_string(&file).unwrap();
            read += 1;
            let shown = file.strip_prefix(&workspace).unwrap_or(&file).to_owned();
            for Finding { line, text } in findings(&source, &shown) {
                report.push(format!("{}:{line}: {text:?}", shown.display()));
            }
        }
    }
    // Un chemin faux ne doit pas faire passer le test sans rien lire.
    assert!(read > 60, "{read} fichiers lus seulement");
    assert!(
        report.is_empty(),
        "{} texte(s) d'interface hors des catalogues (F187) :\n{}",
        report.len(),
        report.join("\n")
    );
}

fn strings(source: &str) -> Vec<String> {
    tokens(source)
        .into_iter()
        .filter_map(|token| match token {
            Token::Str { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn lexer_decodes_normal_and_raw_strings() {
    let source = r###"
        let a = "un \"deux\" \u{e9}t\x41\n";
        let b = r"brut \n";
        let c = r#"avec "guillemets""#;
        let d = "suite \
                 de ligne";
        let e = b"octets"; let f = br#"octets"#; let g = r#type;
    "###;
    assert_eq!(
        strings(source),
        [
            "un \"deux\" étA\n",
            "brut \\n",
            "avec \"guillemets\"",
            "suite de ligne",
        ]
    );
}

#[test]
fn lexer_skips_comments_and_tells_chars_from_lifetimes() {
    let source = r#"
        // "commentaire"
        /* "bloc /* "imbriqué" */ toujours" */
        /// "documentation"
        fn f<'a>(x: &'a str) -> char { let q = '"'; let e = '\''; "vu" }
    "#;
    assert_eq!(strings(source), ["vu"]);
    let lines: Vec<usize> = tokens("\n\n  \"trois\"")
        .into_iter()
        .filter_map(|token| match token {
            Token::Str { line, .. } => Some(line),
            _ => None,
        })
        .collect();
    assert_eq!(lines, [3]);
}

fn found(source: &str) -> Vec<String> {
    findings(source, Path::new("crates/client/src/views/home.rs"))
        .into_iter()
        .map(|f| f.text)
        .collect()
}

#[test]
fn test_code_logs_and_exempt_positions_are_skipped() {
    let source = r#"
        #[derive(Debug, thiserror::Error)]
        enum E { #[error("message d'erreur : {0}")] A(String) }
        #[serde(rename_all = "snake_case")]
        struct S;
        fn f() {
            tracing::warn!("journal : {error}");
            let _ = env!("CARGO_PKG_VERSION");
            div().key_context("Root").font_family("Menlo");
            caption("Texte en dur");
        }
        #[cfg(test)]
        mod tests {
            #[test]
            fn t() { assert_eq!(f(), "Texte de test"); }
        }
        #[cfg(test)]
        fn helper() -> &'static str { "Aide de test" }
        const APRES: &str = "Après les tests";
    "#;
    assert_eq!(found(source), ["Texte en dur", "Après les tests"]);
    assert!(found("#![cfg(test)]\nconst A: &str = \"Tout le fichier\";").is_empty());
    // Un attribut non exempté est lu comme du code.
    assert_eq!(
        found(r#"#[doc = "Documentation"] fn f() {}"#),
        ["Documentation"]
    );
}

/// `#[cfg(test)]` ne saute que ce qu'il porte : un champ, une variante, un
/// champ de littéral, un bras de `match`, une instruction, un élément.
#[test]
fn cfg_test_skips_only_what_it_marks() {
    let field = r#"struct S { a: u8, #[cfg(test)] probe: Map<K, V>, b: u8 }
        impl S { fn f() { caption("Après le champ"); } }"#;
    assert_eq!(found(field), ["Après le champ"]);
    let last_field = r#"struct S { #[cfg(test)] probe: u8 }
        const A: &str = "Après le dernier champ";"#;
    assert_eq!(found(last_field), ["Après le dernier champ"]);
    let variant = r#"enum Link { #[cfg(test)] Lose, Tick }
        const A: &str = "Après la variante";"#;
    assert_eq!(found(variant), ["Après la variante"]);
    let literal = r#"fn f() -> S { S { a, #[cfg(test)] probe, b: "Champ suivant" } }"#;
    assert_eq!(found(literal), ["Champ suivant"]);
    let arm =
        r#"match w { #[cfg(test)] W::Lose => { "Bras de test" } W::Tick => "Bras suivant", }"#;
    assert_eq!(found(arm), ["Bras suivant"]);
    let statement =
        r#"fn f() { #[cfg(test)] let p = s.clone(); caption("Instruction suivante"); }"#;
    assert_eq!(found(statement), ["Instruction suivante"]);
    let items = r#"#[cfg(test)] pub(crate) fn t(a: u8, b: u8) -> Result<A, B> { "Aide de test" }
        fn g() { caption("Élément suivant"); }"#;
    assert_eq!(found(items), ["Élément suivant"]);
}

/// `.context(…)` n'est exempté que dans `main.rs`, `.font_family(…)` que
/// pour une police connue, `%x` que dans un format de date.
#[test]
fn exemptions_hold_only_at_their_position() {
    let launch = r#"fn main() { let d = dirs::data_dir().context("dossier introuvable")?; }"#;
    let main = Path::new("crates/client/src/main.rs");
    assert!(findings(launch, main).is_empty());
    assert_eq!(found(launch), ["dossier introuvable"]);
    assert!(found(r#"div().font_family("Menlo")"#).is_empty());
    assert_eq!(
        found(r#"div().font_family("Police inconnue")"#),
        ["Police inconnue"]
    );
    assert!(found(r#"self.render(utc, "%Y%m%d-%H%M%S")"#).is_empty());
    assert_eq!(found(r#"let a = "%Hors";"#), ["%Hors"]);
    assert_eq!(found(r#"self.render(utc, "%Hors")"#), ["%Hors"]);
}

/// Un mot seul en minuscules est trouvé là où il s'affiche, pas dans un
/// identifiant.
#[test]
fn lowercase_words_are_found_where_they_are_shown() {
    let shown = [
        r#"div().child("annuler")"#,
        r#"caption("ok")"#,
        r#"div().tooltip(Tooltip::text("muet"))"#,
        r#"div().child(SharedString::from("chat"))"#,
        r#"button("confirm-add", "valider", ButtonKind::Primary, None)"#,
        r#"link("remove", "retirer", on_click)"#,
        r#"chip("mute", "muet", false, None)"#,
        r#"danger_chip("delete", "supprimer", on_click)"#,
        r#"toggle("echo", "son", on, intent, ctx)"#,
        r#"heading("salons")"#,
        r#"section_label("audio")"#,
        r#"paragraph("attente")"#,
        r#"two_tone(first, "suite", size, t)"#,
        r#"card("titre", t)"#,
        r#"labeled("nom", input, None, t)"#,
        r#"input.set_placeholder("message", cx)"#,
    ];
    for source in shown {
        assert_eq!(found(source).len(), 1, "{source}");
    }
    let ids = [
        r#"button("confirm-add", label, ButtonKind::Primary, None)"#,
        r#"div().id("rename")"#,
        r#"div().id(SharedString::from("rename"))"#,
        r#"link(SharedString::from("edit"), label, on_click)"#,
        r#"div().child(svg().path("icons/house.svg"))"#,
        r#"div().child("dB")"#,
    ];
    for source in ids {
        assert!(found(source).is_empty(), "{source}");
    }
}

#[test]
fn display_rule_flags_words_and_spares_keys_names_and_placeholders() {
    for text in [
        "Annuler",
        "CANAUX",
        "Mentions @tous",
        "sans son",
        "Début du canal {}",
        "Bannir {} :",
        "Catégorie →",
        "(modifié)",
        "INFO seul",
        "%Hors",
    ] {
        assert!(rules::is_display_text(text, Place::Other), "{text}");
    }
    for text in [
        "close-settings",
        "category-{what}-{}",
        "icons/house.svg",
        "identite-disvoice.json",
        "secondary-a",
        "DISVOICE_VIDEO_IMAGE",
        "https://github.com/smbpunt/disvoice",
        "{} kbit/s",
        "{value:+.0} dB",
        "@{count}",
        "{} — {}",
        "\u{266a}",
        "⌃⌥⇧⌘",
        "Disvoice",
        "macOS",
        "TRACE",
        // Un mot seul en minuscules a la forme d'une clé : il n'est
        // trouvé qu'en position d'affichage.
        "chat",
    ] {
        assert!(!rules::is_display_text(text, Place::Other), "{text}");
    }
    assert!(!rules::is_display_text("%Y%m%d-%H%M%S", Place::DateFormat));
    assert!(rules::is_display_text("chat", Place::Shown));
    assert!(!rules::is_display_text("dB", Place::Shown));
}
