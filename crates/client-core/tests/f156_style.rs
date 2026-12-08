//! F156 : toutes les couleurs, tailles, graisses, rayons, espacements et
//! ombres viennent du thème. Le test lit tout le code du client graphique
//! (`crates/client/src`, sous-dossiers compris), hors tests et hors
//! exclusions de [`EXCLUDED`], et échoue sur chaque valeur de style écrite
//! en dur, avec `fichier:ligne`. La règle exacte est dans `f156/mod.rs`.
//! Il tourne dans `client-core` pour passer aussi sur la CI Linux, qui ne
//! construit pas le client graphique.

mod f156;

use std::path::{Path, PathBuf};

use f156::{Finding, findings};

/// Dossiers et fichiers non lus, chemin relatif à `crates/client/src` :
/// - `theme` : le thème lui-même, seul endroit où les valeurs sont écrites ;
/// - `tests`, `tests.rs` : fichiers de tests, qui comparent des valeurs.
const EXCLUDED: [&str; 3] = ["theme", "tests", "tests.rs"];

/// Fichiers `.rs` sous `dir`, triés, hors [`EXCLUDED`].
fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if EXCLUDED.contains(&name.as_str()) {
            continue;
        }
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if name.ends_with(".rs") {
            files.push(path);
        }
    }
    files.sort();
    files
}

#[test]
fn views_take_their_style_from_the_theme() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let files = rust_files(&workspace.join("crates/client/src"));
    // Un chemin faux ne doit pas faire passer le test sans rien lire.
    assert!(files.len() > 35, "{} fichiers lus seulement", files.len());
    let mut report = Vec::new();
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        let shown = file.strip_prefix(&workspace).unwrap_or(&file).to_owned();
        for Finding { line, text } in findings(&source) {
            report.push(format!("{}:{line}: {text}", shown.display()));
        }
    }
    assert!(
        report.is_empty(),
        "{} valeur(s) de style écrite(s) en dur, à prendre dans le thème (F156) :\n{}",
        report.len(),
        report.join("\n")
    );
}

fn found(source: &str) -> Vec<String> {
    findings(source).into_iter().map(|f| f.text).collect()
}

fn assert_one(source: &str) {
    assert_eq!(found(source).len(), 1, "{source} : {:?}", found(source));
}

#[test]
fn colours_lengths_and_weights_are_found() {
    let cases = [
        "div().bg(rgb(0xffffff))",
        "div().bg(gpui::rgba(0x000000b3))",
        "let c = hsla(0., 0., 1., 1.);",
        "div().text_color(white())",
        "div().w(px(240.))",
        "div().top(px(-2.))",
        "div().line_height(relative(1.5))",
        "div().opacity(0.85)",
        "div().font_weight(FontWeight::SEMIBOLD)",
        "div().font_family(\"Menlo\")",
    ];
    for source in cases {
        assert_one(source);
    }
}

#[test]
fn named_colour_functions_are_found() {
    for source in [
        "div().bg(red())",
        "div().bg(green())",
        "div().bg(blue())",
        "div().bg(yellow())",
    ] {
        assert_one(source);
    }
}

#[test]
fn hand_built_colours_and_shadows_are_found() {
    for source in [
        "let c = Hsla { h: 0., s: 0., l: 1., a: 1. };",
        "let c = gpui::Rgba { r: 1., g: 1., b: 1., a: 1. };",
        "div().shadow(vec![BoxShadow { blur_radius: px(SIZE), ..shadow }])",
    ] {
        assert_one(source);
    }
}

#[test]
fn built_weights_and_lengths_are_found() {
    assert_one("div().font_weight(FontWeight(700.))");
    assert_one("div().w(Rems(WIDTH).into())");
}

#[test]
fn renamed_colour_imports_are_found() {
    assert_one("use gpui::rgb as colour;");
    assert_one("use gpui::{div, hsla as shade};");
}

#[test]
fn text_decoration_sizes_are_found() {
    assert_one("div().text_decoration_1()");
    assert!(found("div().text_decoration_0().text_decoration_solid()").is_empty());
}

#[test]
fn a_number_on_the_next_line_is_found() {
    let findings = findings("div()\n    .w(px(\n        8.,\n    ))");
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].line, 2);
}

#[test]
fn a_number_anywhere_in_an_opacity_is_found() {
    assert_one("div().opacity(if muted { t.opacity.muted } else { 0.5 })");
    assert_one("div().opacity(t.opacity.muted * 2.)");
    assert!(found("div().opacity(t.opacity.muted)").is_empty());
}

#[test]
fn size_shortcuts_are_found() {
    for shortcut in [
        "p_2",
        "px_4",
        "py_1",
        "pl_3",
        "mt_4",
        "mb_1",
        "gap_2",
        "gap_1p5",
        "gap_x_2",
        "w_8",
        "h_6",
        "size_4",
        "max_w_96",
        "top_1",
        "rounded_md",
        "rounded_sm",
        "border_1",
        "border_b_1",
        "border_2",
        "shadow_lg",
        "text_xs",
        "text_sm",
        "text_xl",
        "text_base",
        "inset_neg_1",
    ] {
        assert_one(&format!("div().{shortcut}()"));
    }
}

#[test]
fn neutral_layout_and_theme_values_are_allowed() {
    let allowed = [
        "div().flex().flex_1().flex_col().items_center().justify_between()",
        "div().w_full().h_full().size_full().min_w_0().min_h_0().inset_0().top_0()",
        "div().rounded_full().shadow_none().w_auto().w_1_2().overflow_y_scroll()",
        "div().p(t.space.md).gap(t.space.sm).text_size(t.text.sm).bg(t.color.panel)",
        "div().text_color(t.color.text).border_color(t.color.border).truncate()",
        "div().w(px(f32::from(width))).left(relative(fraction))",
        "div().font_family(t.font.mono).font_weight(t.weight.semibold)",
        // Calcul sur le thème et longueur nommée.
        "div().p(t.space.md * 2.).w(px(WIDTH)).size(relative(1.))",
        // Le type d'une valeur, pas une valeur construite.
        "fn colour(t: &Theme) -> Hsla { t.color.text }\nimpl From<X> for Rgba { }",
        // Dans un commentaire, une chaîne ou un caractère, rien ne compte.
        "// .p_2() rgb(0xffffff)\nlet s = \"rgb(0) .p_2()\"; let c = '\\'';",
    ];
    for source in allowed {
        assert!(found(source).is_empty(), "{source} : {:?}", found(source));
    }
}

#[test]
fn test_code_is_skipped_and_lines_are_kept() {
    let source = "/* bloc\n sur deux lignes */\nfn f() { div().p_2() }\n#[cfg(test)]\nmod tests { fn t() { rgb(0) } }";
    let findings = findings(source);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].line, 3);
    let raw = "let a = r#\"rgb(0) \"quoted\" \"#; div().gap_2();";
    assert_eq!(found(raw).len(), 1);
}

#[test]
fn only_the_marked_item_is_skipped() {
    let source = "#[cfg(test)]\n#[allow(dead_code)]\nfn helper() { rgb(0) }\n\
                  #[cfg(test)]\nuse gpui::rgb;\nfn view() { div().p_2() }\n\
                  #[cfg(test)]\nmod tests { fn t() { div().w_8() } }\nfn after() { white() }";
    let findings = findings(source);
    let lines: Vec<usize> = findings.iter().map(|f| f.line).collect();
    assert_eq!(lines, [6, 9], "{findings:?}");
    let whole = "fn a() { div().p_2() }\n#![cfg(test)]\nfn b() { div().p_2() }";
    assert_eq!(found(whole).len(), 1);
}
