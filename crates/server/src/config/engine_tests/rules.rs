//! Invalid files: version, `password`, unknown fields, duplicates,
//! unknown identifiers, each located by line and column.

use super::super::document::DocumentError;
use super::super::parse::{Element, Location, ParseError, Problem, locate, parse};
use super::super::plan::{Plan, PlanError};
use super::super::vocabulary as word;
use super::complete::ANNOTATED;
use super::{Counts, FIXTURE, channel_id, doc, edited};

fn error(text: &str) -> ParseError {
    match parse(text) {
        Ok(_) => panic!("should be refused:\n{text}"),
        Err(error) => error,
    }
}

/// Line (from 1) of the first occurrence of `needle` after `after`.
fn line_of(text: &str, after: &str, needle: &str) -> usize {
    let start = text.find(after).unwrap();
    let offset = start + text[start..].find(needle).unwrap();
    text[..offset].matches('\n').count() + 1
}

#[test]
fn password_is_refused_with_the_environment_variable_named() {
    let text = edited("# Le nom.", "password = \"secret\"\n# Le nom.");
    let error = error(&text);
    assert_eq!(error.problem, Problem::Password);
    assert_eq!(error.location, Location { line: 3, column: 1 });
    let message = error.to_string();
    assert!(message.contains("DISVOICE_INITIAL_PASSWORD"), "{message}");
    assert!(message.starts_with("ligne 3, colonne 1 : "), "{message}");
}

#[test]
fn version_must_be_present_and_equal_to_three() {
    let missing = error(&FIXTURE.replace("config_version = 3\n", ""));
    assert_eq!(missing.problem, Problem::MissingVersion);
    for other in ["1", "4", "\"3\""] {
        let text = FIXTURE.replace("config_version = 3", &format!("config_version = {other}"));
        let error = error(&text);
        assert!(
            matches!(error.problem, Problem::UnsupportedVersion(_)),
            "{other} : {error}"
        );
        assert_eq!(
            error.location,
            Location {
                line: 2,
                column: 18
            }
        );
    }
}

/// A file of the previous version is told apart: it is set aside and written
/// again, not refused like a file that was never valid.
#[test]
fn the_previous_version_is_told_apart() {
    let text = FIXTURE.replace("config_version = 3", "config_version = 2");
    assert_eq!(error(&text).problem, Problem::PreviousVersion);
}

/// The line `line` right after the first header that is `header`.
fn after_header(text: &str, header: &str, line: &str) -> String {
    let text = text.replace("[ storage ]", "[storage]");
    let header = text.find(&format!("\n{header}")).unwrap() + 1;
    let end = header + text[header..].find('\n').unwrap() + 1;
    format!("{}{line}\n{}", &text[..end], &text[end..])
}

/// The file of a more recent server says what to do, and every field to take
/// out at once; a mistyped one is said the same way.
#[test]
fn unknown_fields_say_what_to_do() {
    let one = after_header(ANNOTATED, "[network]", "proxy = true");
    let line = line_of(&one, "", "proxy");
    let expected = "champ inconnu « proxy » : faute de frappe, ou option d'un serveur plus récent ; \
                    dans ce cas, la retirer ou remettre la version plus récente";
    let expected = format!("ligne {line}, colonne 1 : {expected}");
    assert_eq!(error(&one).to_string(), expected);

    let several = after_header(&one, "[defaults]", "slow_mode = 0");
    let several = after_header(&several, "[[channels]]", "slow_mode = 5");
    let several = after_header(&several, "[storage]", "cold = true") + "\n[events]\nkeep = 7\n";
    let refused = error(&several);
    let line = line_of(&several, "", "[events]");
    assert_eq!(refused.location.line, line, "{refused}");
    let message = refused.to_string();
    let named = "champs inconnus « events », « proxy », « slow_mode », « cold » : fautes de frappe";
    assert!(message.contains(named), "{message}");
    let end = "dans ce cas, les retirer ou remettre la version plus récente";
    assert!(message.ends_with(end), "{message}");
}

/// Every table of the file is looked at; more names than a message can hold are
/// cut.
#[test]
fn unknown_fields_are_found_in_every_table() {
    let sections = word::SECTIONS.iter();
    let mut headers: Vec<String> = sections.map(|(name, _)| format!("[{name}]")).collect();
    let blocks = [word::BLOCKS, &["categories.channels"]].concat();
    headers.extend(blocks.iter().map(|name| format!("[[{name}]]")));
    // The reading stops at the root, before the others.
    let first = ANNOTATED.replacen("config_version", "first = 1\nconfig_version", 1);
    for header in headers {
        let message = error(&after_header(&first, &header, "other = 1")).to_string();
        let named = "champs inconnus « first », « other » :";
        assert!(message.contains(named), "{header}: {message}");
    }
    let many: String = (0..5000).map(|n| format!("x{n} = 1\n")).collect();
    let message = error(&(many + ANNOTATED)).to_string();
    assert!(message.contains("« x8 », « x9 », … :"), "{message}");
}

#[test]
fn unknown_fields_and_bad_values_are_located() {
    let text = edited(
        "# Son type.\ntype = \"text\"\n\n# Le salon",
        "couleur = \"bleu\"\ntype = \"text\"\n\n# Le salon",
    );
    let unknown = error(&text);
    assert_eq!(unknown.problem, Problem::UnknownField("couleur".to_owned()));
    assert_eq!(
        unknown.location.line,
        line_of(&text, "name = \"accueil\"", "couleur")
    );

    let text = edited("bitrate_kbps = 96", "bitrate_kbps = 300");
    let bad = error(&text);
    assert!(matches!(
        bad.problem,
        Problem::InvalidValue {
            field: "bitrate_kbps",
            ..
        }
    ));
    assert_eq!(
        bad.location,
        Location {
            line: line_of(&text, "", "= 300"),
            column: 16
        }
    );

    let text = edited(
        "type = \"text\"\n# Son historique.",
        "type = \"text\"\nbitrate_kbps = 64\n# Son historique.",
    );
    assert!(matches!(
        error(&text).problem,
        Problem::InvalidValue {
            field: "bitrate_kbps",
            ..
        }
    ));

    let syntax = error("config_version = 3\nname = \n");
    assert!(matches!(syntax.problem, Problem::Syntax(_)));
    assert_eq!(syntax.location.line, 2);

    let missing = error(&edited("# Son nom.\nname = \"Jeux\"", "# Plus de nom."));
    assert_eq!(missing.problem, Problem::MissingField("name"));
}

#[test]
fn duplicate_identifiers_are_refused_at_the_second_occurrence() {
    let text = edited("id = 4", "id = 2");
    let duplicate = error(&text);
    assert_eq!(
        duplicate.problem,
        Problem::Document(DocumentError::DuplicateChannelId(channel_id(2)))
    );
    assert_eq!(
        duplicate.location,
        Location {
            line: line_of(&text, "# La partie.", "id = 2"),
            column: 6
        }
    );

    let text = edited(
        "id = 2\n# Son nom.\nname = \"Jeux\"",
        "id = 1\n# Son nom.\nname = \"Jeux\"",
    );
    let duplicate = error(&text);
    assert!(matches!(
        duplicate.problem,
        Problem::Document(DocumentError::DuplicateCategoryId(_))
    ));
    assert_eq!(
        duplicate.location.line,
        line_of(&text, "# Les jeux.", "id = 1")
    );

    let key = super::KEY_A;
    let text = edited(
        &format!("admins = [\"{key}\"]"),
        &format!("admins = [\"{key}\", \"{key}\"]"),
    );
    assert!(matches!(
        error(&text).problem,
        Problem::Document(DocumentError::DuplicateAdmin(_))
    ));
    let text = edited("audio_port = 7444", "audio_port = 7443");
    assert_eq!(
        error(&text).problem,
        Problem::Document(DocumentError::SamePorts)
    );
}

#[test]
fn unknown_identifier_makes_the_plan_refused_and_is_located() {
    let current = doc(FIXTURE);
    let text = edited("id = 4", "id = 99");
    let refused = Plan::new(&current, &doc(&text), &Counts::default());
    assert_eq!(refused, Err(PlanError::UnknownChannelId(channel_id(99))));
    let location = locate(&text, &Element::Channel(channel_id(99)), 0);
    assert_eq!(
        location.map(|l| l.line),
        Some(line_of(&text, "# La partie.", "id = 99"))
    );

    let text = edited(
        "id = 2\n# Son nom.\nname = \"Jeux\"",
        "id = 7\n# Son nom.\nname = \"Jeux\"",
    );
    let refused = Plan::new(&current, &doc(&text), &Counts::default());
    assert!(matches!(refused, Err(PlanError::UnknownCategoryId(_))));
}

#[test]
fn element_without_identifier_is_created() {
    let text = format!(
        "{FIXTURE}\n# Nouveau.\n[[categories.channels]]\n# Nom.\nname = \"nouveau\"\n# Type.\ntype = \"text\"\n"
    );
    let plan = Plan::new(&doc(FIXTURE), &doc(&text), &Counts::default()).unwrap();
    assert_eq!(plan.lines(), ["crée le canal texte #nouveau dans « Jeux »"]);
    assert!(!plan.has_deletions());
}
