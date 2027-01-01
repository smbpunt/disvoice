//! Settings of the channels in the file (F604, F611): each of them for the
//! server, a category and a channel, read, described, patched both ways, and
//! what is refused, with its line.

use disvoice_protocol::{ChannelAction, RoleName, SettingKey};
use toml_edit::DocumentMut;

use super::super::diff::diff;
use super::super::document::{DocumentError, NamedOwn, RolesError};
use super::super::parse::{ParseError, Problem, parse};
use super::super::patch::patch;
use super::super::plan::Plan;
use super::super::render::render;
use super::super::vocabulary::setting_key;
use super::{Counts, FIXTURE, assert_fully_commented, doc, edited};
use crate::channel_settings::Inherited;

/// Each setting: its line, other than in the fixture, and its sentence.
const CASES: [(&str, &str); 15] = [
    ("view = [\"Raid\"]", "voir et rejoindre : Raid"),
    ("write = []", "écrire : admins seulement"),
    ("react = [\"Membre\", \"Raid\"]", "réagir : Membre, Raid"),
    (
        "send_files = [\"Tout le monde\"]",
        "envoyer des fichiers : Tout le monde",
    ),
    (
        "mention_everyone = [\"Membre\"]",
        "mentionner tout le monde : Membre",
    ),
    ("speak = []", "parler : admins seulement"),
    ("share = []", "partager son écran : admins seulement"),
    ("webcam = [\"Raid\"]", "allumer sa webcam : Raid"),
    ("launch = []", "lancer musique et vidéos : admins seulement"),
    (
        "control = [\"Membre\"]",
        "contrôler celles des autres : Membre",
    ),
    ("history = \"full\"", "historique complet"),
    ("formatting = \"disabled\"", "mise en forme désactivée"),
    ("keep_files = 30", "fichiers gardés 30 jours"),
    ("keep_messages = 90", "messages gardés 90 jours"),
    ("bitrate_kbps = 128", "débit 128 kbit/s"),
];

fn key_of(line: &str) -> &str {
    line.split_once(" = ").unwrap().0
}

/// The fixture with this line in `[defaults]`.
fn in_defaults(line: &str) -> String {
    let (before, defaults) = FIXTURE.split_once("[defaults]\n").unwrap();
    let start = format!("{} = ", key_of(line));
    let current = defaults.lines().find(|known| known.starts_with(&start));
    let changed = defaults.replacen(current.unwrap(), line, 1);
    format!("{before}[defaults]\n{changed}")
}

/// The fixture with this line in the category « Jeux ».
fn in_category(line: &str) -> String {
    let name = "name = \"Jeux\"\n";
    edited(name, &format!("{name}# x\n{line}\n"))
}

/// The fixture with this line in its voice channel, without its bitrate.
fn in_channel(line: &str) -> String {
    edited("bitrate_kbps = 96", line)
}

fn planned(before: &str, after: &str) -> Vec<String> {
    let plan = Plan::new(&doc(before), &doc(after), &Counts::default()).unwrap();
    plan.lines().to_vec()
}

/// `before` patched to say what `after` says.
fn patched(before: &str, after: &str) -> String {
    let mut toml: DocumentMut = before.parse().unwrap();
    patch(&mut toml, &diff(&doc(before), &doc(after))).unwrap();
    let text = toml.to_string();
    assert_eq!(doc(&text), doc(after), "{text}");
    assert_fully_commented(&text);
    text
}

/// F611: every setting, at every level, is read, described and written; given
/// back to what is above, its line leaves.
#[test]
fn each_setting_is_read_planned_and_patched_at_each_level() {
    let keys: Vec<&str> = SettingKey::all().map(setting_key).collect();
    assert_eq!(keys, CASES.map(|(line, _)| key_of(line)));
    for (line, sentence) in CASES {
        let after = in_defaults(line);
        let expected = format!("modifie tous les canaux : {sentence}");
        assert_eq!(planned(FIXTURE, &after), [expected]);
        assert!(patched(FIXTURE, &after).contains(line));
        assert_eq!(doc(&render(&doc(&after))), doc(&after));

        let places = [
            (FIXTURE.to_owned(), in_category(line), "« Jeux »"),
            (in_channel(""), in_channel(line), "#Partie"),
        ];
        for (before, after, place) in places {
            let lines = planned(&before, &after);
            assert_eq!(lines.len(), 1, "{line}: {lines:?}");
            assert!(lines[0].contains(place), "{lines:?}");
            assert!(lines[0].ends_with(sentence), "{lines:?}");
            let written = patched(&before, &after);
            assert!(written.contains(line), "{written}");
            assert_eq!(doc(&render(&doc(&after))), doc(&after));
            let followed = planned(&after, &before);
            assert!(followed[0].ends_with("comme au-dessus"), "{followed:?}");
            assert!(!patched(&written, &before).contains(line));
        }
    }
}

/// F604: a list written empty is for the admins alone; one that is absent
/// follows. Neither is read nor written as the other.
#[test]
fn an_empty_list_is_not_an_absent_one() {
    let view = |text: &str| {
        let document = doc(text);
        let own: &NamedOwn = &document.categories()[1].channels[0].settings.own;
        own.allowed.get(ChannelAction::View).clone()
    };
    let (absent, empty) = (in_channel(""), in_channel("view = []"));
    assert_eq!(view(&absent), Inherited::Follow);
    assert_eq!(view(&empty), Inherited::Own(Default::default()));
    assert!(render(&doc(&empty)).contains("\nview = []\n"));
    assert!(!render(&doc(&absent)).contains("\nview = []\n"));
}

/// Whoever reads the file is never left to guess what is open: the section and
/// each of its lines are required.
#[test]
fn a_default_that_is_missing_is_refused() {
    let problem = |text: &str| parse(text).map(|_| ()).unwrap_err().problem;
    for (line, _) in CASES {
        let key = key_of(line);
        let text = in_defaults(&format!("{key} = 0")).replacen(&format!("{key} = 0\n"), "", 1);
        let missing = problem(&text);
        assert!(
            matches!(missing, Problem::MissingField(field) if field == key),
            "{missing:?}"
        );
    }
    let (start, rest) = FIXTURE.split_once("[defaults]\n").unwrap();
    let (_, rest) = rest.split_once("# Un fâcheux.").unwrap();
    let without = format!("{start}# Un fâcheux.{rest}");
    assert_eq!(problem(&without), Problem::MissingField("defaults"));
}

#[test]
fn a_voice_setting_of_a_text_channel_is_refused_with_its_line() {
    let voice = ["speak", "share", "webcam", "launch", "control"];
    let lines = voice.map(|key| format!("{key} = []"));
    for line in lines
        .iter()
        .map(String::as_str)
        .chain(["bitrate_kbps = 64"])
    {
        let text = edited(
            "name = \"accueil\"\n",
            &format!("name = \"accueil\"\n{line}\n"),
        );
        let ParseError { location, problem } = parse(&text).map(|_| ()).unwrap_err();
        let start = text.find("name = \"accueil\"").unwrap();
        let expected = text[..start].lines().count() + 2;
        assert_eq!(location.line, expected, "{line}");
        let refused = Problem::InvalidValue {
            field: CASES
                .map(|(line, _)| key_of(line))
                .into_iter()
                .find(|key| line.starts_with(key))
                .unwrap(),
            reason: "un canal texte n'a pas ce réglage".to_owned(),
        };
        assert_eq!(problem, refused);
    }
}

/// X194, F618: a list quotes a role of the server, neither that of the admins
/// nor that of the visitors; wherever it is, the line is told.
#[test]
fn a_role_that_is_never_in_a_list_or_unknown_refuses_the_file() {
    let name = |text: &str| RoleName::new(text).unwrap();
    for (role, refused) in [
        ("Admin", RolesError::NeverListed(name("Admin"))),
        ("Visiteur", RolesError::NeverListed(name("Visiteur"))),
        ("Fantôme", RolesError::Unknown(name("Fantôme"))),
    ] {
        let line = format!("view = [\"{role}\"]");
        for target in [in_defaults(&line), in_category(&line), in_channel(&line)] {
            let error = parse(&target).map(|_| ()).unwrap_err();
            let refused = Problem::Document(DocumentError::Roles(refused.clone()));
            assert_eq!(error.problem, refused);
            let start = target.find(&line).unwrap();
            assert_eq!(
                error.location.line,
                target[..start].matches('\n').count() + 1
            );
        }
    }
}

/// A new channel, or a new category, says the settings that it does not follow.
#[test]
fn what_is_created_says_its_own_settings() {
    let created = |block: &str| {
        let lines = planned(
            FIXTURE,
            &edited("# L'accueil.", &format!("{block}\n# L'accueil.")),
        );
        lines
            .into_iter()
            .find(|line| line.starts_with("crée"))
            .unwrap()
    };
    let channel = "[[channels]]\nname = \"scène\"\ntype = \"voice\"\n";
    let followed = created(channel);
    assert!(
        followed.contains("#scène") && !followed.contains(','),
        "{followed}"
    );
    let own = created(&format!("{channel}speak = [\"Raid\"]\n"));
    assert!(own.ends_with(", parler : Raid"), "{own}");
    let category = format!("{FIXTURE}\n[[categories]]\nname = \"Raids\"\nview = []\n");
    let lines = planned(FIXTURE, &category);
    assert!(
        lines[0].ends_with(", voir et rejoindre : admins seulement"),
        "{lines:?}"
    );
}
