//! F156: all colours, sizes, weights, radii, spacings and
//! shadows come from the theme. The test reads all the code of the graphical client
//! (`crates/client/src`, subfolders included), outside tests and outside
//! the exclusions of [`EXCLUDED`], and fails on each hard-coded
//! style value, with `file:line`. The exact rule is in `f156/mod.rs`.
//! It runs in `client-core` so as to also pass on the Linux CI, which does not
//! build the graphical client.

mod f156;

use std::path::{Path, PathBuf};

use f156::{Finding, findings};

/// Folders and files not read, path relative to `crates/client/src`:
/// - `theme`: the theme itself, the only place where values are written;
/// - `tests`, `tests.rs`: test files, which compare values.
const EXCLUDED: [&str; 3] = ["theme", "tests", "tests.rs"];

/// `.rs` files under `dir`, sorted, outside [`EXCLUDED`].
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
    // A wrong path must not make the test pass without reading anything.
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
        "{} hard-coded style value(s), to take from the theme (F156):\n{}",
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

/// F490, F495: a view takes its shadows and its fonts from the theme only.
#[test]
fn shadows_and_fonts_from_elsewhere_are_found() {
    for source in [
        "div().shadow(vec![])",
        "div().shadow(HALO.to_vec())",
        "div().shadow(glow(&t))",
        "div().font_family(crate::fonts::SERIF_FAMILY)",
        "div().font_family(FAMILY)",
        "let face = font(FAMILY);",
        "run.font.family = SERIF_FAMILY.into();",
        "let face = Font { family, ..face };",
    ] {
        assert_one(source);
    }
    for source in [
        "div().shadow(t.shadow.card.clone())",
        "div().shadow(speaking_halo(participant.speaking, t))",
        "div().font_family(t.font.title.family)",
        "let face = font(t.font.ui);",
        "run.font.family = t.font.code.into();",
        "let same = style.font() == face && a.family == b.family;",
    ] {
        assert!(found(source).is_empty(), "{source} : {:?}", found(source));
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
        // Calculation on the theme and named length.
        "div().p(t.space.md * 2.).w(px(WIDTH)).size(relative(1.))",
        // The type of a value, not a constructed value.
        "fn colour(t: &Theme) -> Hsla { t.color.text }\nimpl From<X> for Rgba { }",
        // In a comment, a string or a character, nothing counts.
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
