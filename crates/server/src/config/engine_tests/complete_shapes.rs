//! Places and shapes of the lines added to a file (F627): root, sections,
//! dotted keys, and what is refused.

use super::super::complete::{CompleteError, complete};
use super::super::parse::{Problem, parse};
use super::complete::{ANNOTATED, all_options, completed};
use super::{FIXTURE, doc, edited};
use crate::channel_settings::fixtures::STARTING_DEFAULTS;

const ROOT: &str = "config_version = 3\nname = \"S\"\nmax_users = 50\nadmins = []\n";
const NETWORK: &str =
    "[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 1\naudio_port = 2\n";

/// Problem, line and column of a refusal.
fn refusal(text: &str) -> (Problem, usize, usize) {
    let state = doc(ANNOTATED);
    match complete(text, &all_options(), &state) {
        Err(CompleteError::Refused(error)) => {
            (error.problem, error.location.line, error.location.column)
        }
        other => panic!("not refused: {other:?}\n{text}"),
    }
}

/// An option of the root goes after the others, before the first section; one
/// of a section after its last one.
#[test]
fn options_go_after_the_others_of_their_table() {
    let text = ANNOTATED
        .replace("max_users = 12\n", "")
        .replace("audio_port = 9001\n", "");
    let (after, _) = completed(&text, &doc(ANNOTATED));
    let root = "\n]\n\n# Nombre maximum d'utilisateurs connectés en même temps, de 1 à 1000.\n\
                # Au-delà, les nouvelles connexions sont refusées.\nmax_users = 12\n\
                # Une note sous les admins.\n\n[network]  # redémarrer après\n";
    assert!(after.contains(root), "{after}");
    let port = "# docker-compose.yml.\naudio_port = 9001\n\n[ storage ]\n";
    assert!(after.contains(port), "{after}");
}

/// A missing section goes to the end, with its own comment.
#[test]
fn a_missing_section_goes_to_the_end() {
    let state = doc(&format!("{FIXTURE}\n[profile]\nlinks = false\n"));
    let (after, added) = completed(FIXTURE, &state);
    let end = "\n# Parties du profil des membres que le serveur autorise.";
    let profile = after.find(end).unwrap();
    assert!(profile > after.find("name = \"Partie\"").unwrap());
    let lines = "[profile]\n# Photos de profil : true (autorisées) ou false.\nphotos = true\n";
    assert!(after[profile..].contains(lines), "{after}");
    assert!(after.contains("\nlinks = false\n"));
    assert!(added.contains(&"profile.links".to_owned()));
}

/// The last section of the file is completed before the missing ones, whatever
/// their order in a new file, and whether its last line has an end or not.
#[test]
fn an_incomplete_last_section_comes_before_the_missing_ones() {
    let state = doc(ANNOTATED);
    let base = ANNOTATED.find("[ storage ]").unwrap();
    let blocks = ANNOTATED.find("[[roles]]").unwrap();
    let base = format!("{}{}", &ANNOTATED[..base], &ANNOTATED[blocks..]);
    for last in [
        "[profile]\nphotos = false",
        "[playback]",
        "[storage]\nalert_percent = 90",
    ] {
        for end in ["", "\n", "\n\n# Fin.\n"] {
            let (after, _) = completed(&format!("{base}{last}{end}"), &state);
            assert_eq!(doc(&after), state, "{last}");
        }
    }
}

/// A section written without any option is filled under its header.
#[test]
fn an_empty_section_is_filled() {
    let note = "# Rien ici pour l'instant.\n# alert_percent = 70\n";
    let text = format!("{FIXTURE}\n[storage]   # plus tard\n{note}\n[profile]\n");
    let state = doc(&format!("{FIXTURE}\n[storage]\nalert_percent = 55\n"));
    let (after, _) = completed(&text, &state);
    assert_eq!(doc(&after), state);
    assert!(
        after.contains("\n[storage]   # plus tard\n\n# Taille"),
        "{after}"
    );
    assert!(after.contains(&format!("\ngif_library = \"enabled\"\n{note}\n[profile]\n")));
    assert_eq!(after.matches("[storage]").count(), 1);
}

/// A section written in dotted keys is completed the same way: no header may
/// follow it.
#[test]
fn a_section_in_dotted_keys_is_completed_in_dotted_keys() {
    let dotted = "storage.max_file_mb = 20   # assez\n\"profile\".photos = false\n";
    let text = format!("{ROOT}{dotted}{NETWORK}{STARTING_DEFAULTS}");
    let state = doc(&format!(
        "{ROOT}{NETWORK}{STARTING_DEFAULTS}[storage]\nmax_file_mb = 20\nalert_percent = 60\n\
         [profile]\nphotos = false\ntaglines = false\n"
    ));
    let (after, added) = completed(&text, &state);
    assert_eq!(doc(&after), state);
    assert!(after.contains("\nstorage.alert_percent = 60\n"), "{after}");
    assert!(after.contains("\nprofile.taglines = false\n"), "{after}");
    assert!(!after.contains("[storage]"), "{after}");
    assert!(added.contains(&"server_photo".to_owned()));
}

/// A byte order mark, and a value with the sign of a comment or a line feed in
/// it, do not move what is added.
#[test]
fn marks_and_signs_in_the_text_do_not_move_the_lines() {
    let text = format!(
        "\u{feff}config_version = 3\nadmins = [ # ]\n]\nmax_users = 7\nname = \"\"\"\n# a = [b]\"\"\" # c\n\
         {NETWORK}{STARTING_DEFAULTS}"
    );
    let state = doc(text.trim_start_matches('\u{feff}'));
    let (after, added) = completed(&text, &state);
    assert!(after.starts_with("\u{feff}config_version = 3\nadmins = [ # ]\n"));
    assert!(
        after.contains("# a = [b]\"\"\" # c\n\n# Photo du serveur"),
        "{after}"
    );
    assert!(added.contains(&"server_photo".to_owned()));
    assert_eq!(doc(&after), state);
}

/// Only a file of this version is completed: an older one lacks everything, and
/// a newer one may mean something else.
#[test]
fn another_version_is_refused() {
    let version = |text: &str| refusal(&edited("config_version = 3\n", text)).0;
    assert_eq!(version(""), Problem::MissingVersion);
    assert_eq!(version("config_version = 2\n"), Problem::PreviousVersion);
    let newer = Problem::UnsupportedVersion("4".to_owned());
    assert_eq!(version("config_version = 4\n"), newer);
}

/// A file that the strict reading refuses for something else than a missing
/// line still is, located in the text that its admin has.
#[test]
fn a_file_wrong_elsewhere_is_refused_where_it_is() {
    let cases = [
        ("name = \"Partie\"", "name = \"Partie\"\ncouleur = 1"),
        ("bitrate_kbps = 96", "bitrate_kbps = 9600"),
        ("audio_port = 7444", "audio_port = 7443"),
        ("max_users = 50", "max_users = 0"),
        ("view = [\"Membre\"]", "view = [\"Personne\"]"),
        ("color = \"gray\"", "color = \"grey\""),
        (
            "# Ses droits.\nrights = []\n\n# Les membres.",
            "# Les membres.",
        ),
        ("admins = [", "admins = [["),
        ("# Les jeux.", "[storage]\nmax_file_mb = 0\n# Les jeux."),
        ("# Les jeux.", "[profile.photos]\na = 1\n# Les jeux."),
        (
            "# Les jeux.",
            "[storage]\n[storage.more]\na = 1\n# Les jeux.",
        ),
    ];
    for (from, to) in cases {
        let text = edited(from, to);
        let strict = parse(&text).unwrap_err();
        let expected = (strict.problem, strict.location.line, strict.location.column);
        assert_eq!(refusal(&text), expected, "{to}");
    }
    let inline = format!("storage = {{ max_file_mb = 5 }}\n{FIXTURE}");
    let strict = parse(&inline).unwrap_err();
    assert_eq!(refusal(&inline), (strict.problem, 1, 11));
    // The end of a line that has none is not among the lines added.
    let last = edited("bitrate_kbps = 96", "bitrate_kbps = 1");
    let strict = parse(last.trim_end()).unwrap_err();
    assert_eq!(refusal(last.trim_end()).1, strict.location.line);
}
