//! A value that does not change stays as the admin wrote it, with the comments
//! inside its list (F80, F632): only what changes is written again.

use toml_edit::DocumentMut;

use super::super::diff::diff;
use super::super::patch::patch;
use super::{FIXTURE, doc, edited};

/// The file once it describes `target`.
fn patched(file: &str, target: &str) -> String {
    let changes = diff(&doc(file), &doc(target));
    assert!(!changes.is_empty());
    let mut toml: DocumentMut = file.parse().unwrap();
    patch(&mut toml, &changes).unwrap();
    let text = toml.to_string();
    assert_eq!(doc(&text), doc(target), "{text}");
    text
}

/// Replaces `from`, which is there once.
fn with(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from}");
    text.replace(from, to)
}

/// The identifier that the server writes in the block of a new role changes
/// nothing else there, whatever the order of its rights.
#[test]
fn a_role_that_gets_its_identifier_stays_as_it_is_written() {
    let rights = "rights = [\n    \"see_members\",   # les voir\n    # \"give_roles\",   pas encore\n    \"manage_gifs\",\n]   # assez\n";
    let block = format!(
        "# Les habitués.\n[[roles]]\nname = 'Habitués'   # entre apostrophes\n\
         color   =   \"green\"\nparent = \"\\u004dembre\"\n{rights}\n"
    );
    let file = with(
        FIXTURE,
        "# Les membres.\n",
        &format!("{block}# Les membres.\n"),
    );
    let target = with(&file, "name = 'Habitués'", "id = 99\nname = 'Habitués'");
    let text = patched(&file, &target);
    let (header, fields) = block.split_once("[[roles]]\n").unwrap();
    assert!(text.contains(header) && text.contains(fields), "{text}");
    assert!(text.contains("\nid = 99\n"), "{text}");
}

/// A section written for one of its options keeps the others as they are.
#[test]
fn the_rest_of_a_section_stays_as_it_is_written() {
    let sections = "\n[storage]\nmax_file_mb = 10\ntotal_quota_mb = 5_00   # assez\n\
        member_quota_mb = 0x32\nalert_percent = 90\ngif_library = 'enabled'\n\
        \n[link_previews]\nenabled = true\nallowed_domains = []\nblocked_domains = [\n    \
        \"pub.example\",   # trop de pub\n    # \"autre.example\",\n]\n";
    let file = format!("{FIXTURE}{sections}");
    let target = with(&file, "max_file_mb = 10", "max_file_mb = 20");
    let target = with(
        &target,
        "allowed_domains = []",
        "allowed_domains = [\"permis.example\"]",
    );
    assert_eq!(patched(&file, &target), target);
}

/// A value that changes is written, in a list too.
#[test]
fn a_value_that_changes_is_written() {
    let file = with(
        &edited("rights = []", "rights = [\"see_members\", \"manage_gifs\"]"),
        "max_users = 50",
        "max_users = 5_0",
    );
    for (from, to) in [
        (
            "\"see_members\", \"manage_gifs\"",
            "\"see_members\", \"give_roles\"",
        ),
        ("\"see_members\", \"manage_gifs\"", "\"see_members\""),
        ("max_users = 5_0", "max_users = 51"),
    ] {
        patched(&file, &with(&file, from, to));
    }
}
