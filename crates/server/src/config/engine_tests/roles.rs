//! Roles of the file (F592, F593, F595, F618): each refusal with its line, each
//! field read, planned and patched, and the names that the lists follow.

use disvoice_protocol::{ChannelAction, MAX_ROLES, RoleKind, RoleName, SettingKey};
use toml_edit::DocumentMut;

use super::super::diff::{Change, RoleChange, diff};
use super::super::document::{DocumentError, RolesError};
use super::super::parse::{Problem, parse};
use super::super::patch::patch;
use super::super::plan::{Plan, PlanError};
use super::super::rebase::{rebase, since};
use super::super::render::render;
use super::super::vocabulary::setting_key;
use super::{Counts, FIXTURE, assert_fully_commented, doc, edited};

const RAID: &str = "id = 65\n# Son nom.\nname = \"Raid\"";
const MEMBER: &str = "id = 64\n# Son nom.\nname = \"Membre\"";
const RAID_PARENT: &str = "parent = \"Membre\"";
const MEMBER_PARENT: &str = "parent = \"Tout le monde\"";

fn name(name: &str) -> RoleName {
    RoleName::new(name).unwrap()
}

/// Line of the only place where the file says this.
fn line_of(text: &str, needle: &str) -> usize {
    assert_eq!(text.matches(needle).count(), 1, "{needle}\n{text}");
    let start = text.find(needle).unwrap();
    text[..start].matches('\n').count() + 1
}

/// Block that starts at the comment `from`, and ends at the comment `to`.
fn without(from: &str, to: &str) -> String {
    let (start, end) = (FIXTURE.find(from).unwrap(), FIXTURE.find(to).unwrap());
    format!("{}{}", &FIXTURE[..start], &FIXTURE[end..])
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

/// A name taken, an identifier taken, a parent that may not be one or that goes
/// round: the whole file is refused, with the line to correct.
#[test]
fn inconsistent_roles_are_refused_with_their_line() {
    let never = |parent: &str| RolesError::NeverParent {
        role: name("Raid"),
        parent: name(parent),
    };
    for (text, line, refused) in [
        (
            edited(MEMBER, "id = 64\n# Son nom.\nname = \"RAID\""),
            "name = \"RAID\"",
            RolesError::DuplicateName(name("RAID")),
        ),
        (
            edited(MEMBER, "# Le même.\nid = 65\n# Son nom.\nname = \"Membre\""),
            "id = 65\n# Son nom.\nname = \"Membre\"",
            RolesError::DuplicateId(disvoice_protocol::RoleId::new(65).unwrap()),
        ),
        (
            edited(RAID_PARENT, "parent = \"Fantôme\""),
            "parent = \"Fantôme\"",
            RolesError::UnknownParent {
                role: name("Raid"),
                parent: name("Fantôme"),
            },
        ),
        (
            edited(RAID_PARENT, "parent = \"Admin\""),
            "parent = \"Admin\"",
            never("Admin"),
        ),
        (
            edited(RAID_PARENT, "parent = \"Visiteur\""),
            "parent = \"Visiteur\"",
            never("Visiteur"),
        ),
        (
            edited(RAID_PARENT, "parent = \"raid\""),
            "parent = \"raid\"",
            RolesError::Cycle(name("Raid")),
        ),
        (
            edited(MEMBER_PARENT, "parent = \"Raid\""),
            "parent = \"Membre\"",
            RolesError::Cycle(name("Raid")),
        ),
    ] {
        let error = parse(&text).map(|_| ()).unwrap_err();
        let refused = Problem::Document(DocumentError::Roles(refused));
        assert_eq!(error.problem, refused);
        assert_eq!(error.location.line, line_of(&text, line), "{error}");
    }
}

/// F593, F595: the three built-in roles are there, once, at their places.
#[test]
fn a_built_in_role_missing_or_out_of_place_is_refused_with_a_line() {
    let problem = |text: &str| {
        let error = parse(text).map(|_| ()).unwrap_err();
        match error.problem {
            Problem::Document(DocumentError::Roles(refused)) => (refused, error.location.line),
            other => panic!("refusal of the roles expected: {other:?}"),
        }
    };
    let blocks = [
        (RoleKind::Admin, "# Les chefs.", "# Ceux du raid."),
        (RoleKind::Visitor, "# Les visiteurs.", "# Tous.\n"),
        (RoleKind::Everyone, "# Tous.\n", "# Tous les canaux."),
    ];
    for (kind, from, to) in blocks {
        let text = without(from, to);
        let first = text.find("[[roles]]").unwrap();
        let first = text[..first].matches('\n').count() + 1;
        assert_eq!(problem(&text), (RolesError::MissingBuiltIn(kind), first));
    }

    let twice = edited(RAID, &format!("{RAID}\nkind = \"admin\""));
    let twice = twice.replace("parent = \"Membre\"   # ce qu'ils ont aussi\n", "");
    let twice = twice.replacen("rights = []\n", "", 1);
    let second = line_of(&twice, "name = \"Raid\"\nkind = \"admin\"") + 1;
    let refused = RolesError::DuplicateBuiltIn(RoleKind::Admin);
    assert_eq!(problem(&twice), (refused, second));

    let (start, end) = ("# Les visiteurs.", "# Tous.\n");
    let moved = &FIXTURE[FIXTURE.find(start).unwrap()..FIXTURE.find(end).unwrap()];
    let moved = without(start, end).replace("# Les membres.", &format!("{moved}# Les membres."));
    let line = line_of(&moved, "name = \"Visiteur\"");
    assert_eq!(
        problem(&moved),
        (RolesError::Misplaced(name("Visiteur")), line)
    );
}

/// What a role has or not is said on its line: no right is guessed.
#[test]
fn the_fields_of_a_role_are_checked_with_their_line() {
    let cases = [
        ("color = \"pink\"", "color = \"rouge\"", "color"),
        ("rights = [\"see_members\"]", "rights = [\"fly\"]", "rights"),
        ("name = \"Raid\"", "name = \" \"", "name"),
        (
            "name = \"Raid\"",
            "name = \"abcdefghijklmnopqrstuvwxyz1234567\"",
            "name",
        ),
        ("id = 65", "id = 65\nkind = \"custom\"", "kind"),
        (
            "kind = \"visitor\"",
            "kind = \"visitor\"\nparent = \"Membre\"",
            "parent",
        ),
        (
            "kind = \"visitor\"",
            "kind = \"visitor\"\nrights = []",
            "rights",
        ),
        (
            "kind = \"admin\"",
            "kind = \"admin\"\nrights = []",
            "rights",
        ),
    ];
    for (from, to, key) in cases {
        let text = edited(from, to);
        let error = parse(&text).map(|_| ()).unwrap_err();
        assert!(
            matches!(error.problem, Problem::InvalidValue { field, .. } if field == key),
            "{to}: {error}"
        );
        let changed = text.find(to).unwrap() + to.rfind(key).unwrap();
        assert_eq!(
            error.location.line,
            text[..changed].matches('\n').count() + 1,
            "{to}"
        );
    }
    for (line, key) in [
        ("color = \"pink\"\n", "color"),
        (RAID_PARENT, "parent"),
        ("rights = [\"see_members\"]\n", "rights"),
        ("name = \"Raid\"\n", "name"),
    ] {
        let error = parse(&edited(line, "")).map(|_| ()).unwrap_err();
        assert_eq!(error.problem, Problem::MissingField(key));
    }
}

/// F592: no more roles than a server holds.
#[test]
fn a_role_too_many_is_refused() {
    let blocks = |count: usize| {
        let block = |n| {
            format!(
                "[[roles]]\nname = \"r{n}\"\ncolor = \"gray\"\nparent = \"Membre\"\nrights = []\n\n"
            )
        };
        let blocks: String = (0..count).map(block).collect();
        edited("# Ceux du raid.", &format!("{blocks}# Ceux du raid."))
    };
    assert_eq!(doc(&blocks(MAX_ROLES - 5)).roles().len(), MAX_ROLES);
    let error = parse(&blocks(MAX_ROLES - 4)).map(|_| ()).unwrap_err();
    let refused = RolesError::TooMany(name("Tout le monde"));
    assert_eq!(
        error.problem,
        Problem::Document(DocumentError::Roles(refused))
    );
}

/// F618: each field of a role goes from the file to the plan, and back from the
/// server to the file, one line changing.
#[test]
fn each_field_of_a_role_is_read_planned_and_patched() {
    for (from, to, sentence) in [
        (
            "color = \"pink\"",
            "color = \"green\"",
            "« Raid » : couleur verte",
        ),
        (
            "color = \"orange\"",
            "color = \"yellow\"",
            "« Admin » : couleur jaune",
        ),
        (
            RAID_PARENT,
            "parent = \"Tout le monde\"",
            "« Raid » : a aussi les droits de « Tout le monde »",
        ),
        (
            "rights = [\"see_members\"]",
            "rights = [\"manage_channels\", \"give_roles\"]",
            "« Membre » : droits propres : gérer les canaux, donner des rôles",
        ),
        (
            "rights = [\"see_members\"]",
            "rights = []",
            "« Membre » : aucun droit propre",
        ),
    ] {
        let after = edited(from, to);
        assert_eq!(
            planned(FIXTURE, &after),
            [format!("modifie le rôle {sentence}")]
        );
        let text = patched(FIXTURE, &after);
        assert!(text.contains(to), "{text}");
        let changed = text.lines().zip(FIXTURE.lines()).filter(|(a, b)| a != b);
        assert_eq!(changed.count(), 1, "{text}");
        assert_eq!(doc(&render(&doc(&after))), doc(&after));
    }
}

/// A role renamed in a client: its block, the roles under it and every list
/// that quotes it are written with its new name, and the plan is one line.
#[test]
fn a_renamed_role_is_followed_by_what_quotes_it() {
    let quoting = edited(
        "name = \"Jeux\"\n",
        "name = \"Jeux\"\n# Qui voit.\nview = [\"raid\", \"membre\"]\n",
    );
    let quoting = quoting.replace("bitrate_kbps = 96", "speak = [\"Membre\"]");
    let after = quoting
        .replace("\"Membre\"", "\"Habitués\"")
        .replace("\"membre\"", "\"Habitués\"");
    let change = ["renomme le rôle « Membre » en « Habitués »"];
    assert_eq!(planned(&quoting, &after), change);
    let text = patched(&quoting, &after);
    assert!(!text.to_lowercase().contains("\"membre\""), "{text}");
    assert!(
        text.contains("parent = \"Habitués\"   # ce qu'ils ont aussi"),
        "{text}"
    );
    assert!(text.contains("view = [\"raid\", \"Habitués\"]"), "{text}");

    // In the file too, all of them have to say it.
    let only_its_block = edited(MEMBER, "id = 64\n# Son nom.\nname = \"Habitués\"");
    assert!(parse(&only_its_block).is_err());
}

/// Two names exchanged, and the lists with them.
#[test]
fn exchanged_names_are_written_at_once() {
    let text = edited("view = [\"Membre\"]", "view = [\"Raid\"]");
    let after = text
        .replace("\"Membre\"", "\"?\"")
        .replace("\"Raid\"", "\"Membre\"")
        .replace("\"?\"", "\"Raid\"");
    assert_eq!(planned(&text, &after).len(), 2);
    assert!(patched(&text, &after).contains("view = [\"Membre\"]"));
}

/// F80, F89: a created role gets its identifier in the block that the file has;
/// one that is deleted takes its block away, and the plan counts who loses it.
#[test]
fn a_role_is_created_moved_and_deleted() {
    let block = "# Les modos.\n[[roles]]\n# Nom.\nname = \"Modo\"\n# Couleur.\ncolor = \"green\"\n\
        # Parent.\nparent = \"Membre\"\n# Droits.\nrights = [\"moderate_voice\"]\n\n";
    let created = edited("# Ceux du raid.", &format!("{block}# Ceux du raid."));
    let sentence = "crée le rôle « Modo » : a aussi les droits de « Membre », \
        droits propres : modérer le vocal";
    assert_eq!(planned(FIXTURE, &created), [sentence]);
    let with_id = created.replace(
        "# Nom.\nname = \"Modo\"",
        "# Id.\nid = 66\n# Nom.\nname = \"Modo\"",
    );
    for before in [created.as_str(), FIXTURE] {
        let text = patched(before, &with_id);
        assert!(text.contains("id = 66\n"), "{text}");
        assert_eq!(text.contains("# Les modos."), before == created);
    }

    let (raid, member) = ("# Ceux du raid.", "# Les membres.");
    let quoted_no_more = |text: &str| text.replace("[\"Raid\"]", "[]");
    let (known, deleted) = (
        quoted_no_more(FIXTURE),
        quoted_no_more(&without(raid, member)),
    );
    let plan = Plan::new(&doc(&known), &doc(&deleted), &Counts::default()).unwrap();
    assert_eq!(
        plan.lines(),
        ["supprime le rôle « Raid », retiré à 5 membres"]
    );
    assert!(plan.has_deletions());
    assert!(!patched(&known, &deleted).contains("Raid"));

    let raid = &FIXTURE[FIXTURE.find(raid).unwrap()..FIXTURE.find(member).unwrap()];
    let moved = deleted.replace("# Les visiteurs.", &format!("{raid}# Les visiteurs."));
    let lines = planned(&known, &moved);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("déplace le rôle"), "{lines:?}");
    patched(&known, &moved);
}

/// Another role takes the name of the one that goes: the lists that quote this
/// name are now for it.
#[test]
fn the_name_of_a_deleted_role_is_taken_at_once() {
    let text = without("# Ceux du raid.", "# Les membres.").replace("\"Membre\"", "\"Raid\"");
    let lines = planned(FIXTURE, &text);
    for part in [
        "supprime le rôle « Raid »",
        "renomme le rôle « Membre »",
        "#accueil",
    ] {
        assert!(
            lines.iter().any(|line| line.contains(part)),
            "{part}: {lines:?}"
        );
    }
    patched(FIXTURE, &text);
}

/// A role that leaves the file while a list still quotes it: refused, at the
/// line of the list.
#[test]
fn a_deleted_role_leaves_the_lists_first() {
    for key in SettingKey::all().filter(|key| matches!(key, SettingKey::Allowed { .. })) {
        let line = format!("{} = [\"Raid\"]", setting_key(key));
        let text = without("# Ceux du raid.", "# Les membres.");
        let text = text.replace("[\"Raid\"]", "[]");
        let text = text.replace("bitrate_kbps = 96", &line);
        let error = parse(&text).map(|_| ()).unwrap_err();
        let refused = DocumentError::Roles(RolesError::Unknown(name("Raid")));
        assert_eq!(error.problem, Problem::Document(refused));
        assert_eq!(error.location.line, line_of(&text, &line));
    }
}

/// A block without identifier is the role of its kind or of its name: nobody
/// loses it. An identifier that the server does not know is refused.
#[test]
fn a_block_without_identifier_is_the_role_that_it_describes() {
    let bare: String = FIXTURE.split_inclusive('\n').collect::<Vec<_>>().join("");
    let bare = [61, 62, 63, 64, 65].iter().fold(bare, |text, id| {
        text.replace(&format!("# Son id.\nid = {id}\n"), "")
    });
    assert_eq!(bare.matches("id = 6").count(), 0);
    assert!(diff(&doc(FIXTURE), &doc(&bare)).is_empty());
    patched(&bare, FIXTURE);

    let unknown = edited("id = 65", "id = 99");
    let refused = Plan::new(&doc(FIXTURE), &doc(&unknown), &Counts::default());
    let id = disvoice_protocol::RoleId::new(99).unwrap();
    assert_eq!(refused, Err(PlanError::UnknownRoleId(id)));
}

/// F618: what the file changed is applied on a role renamed meanwhile by a
/// client; renamed by both, it has the name of the file.
#[test]
fn a_role_renamed_meanwhile_is_found_again() {
    let renamed = |text: &str, name: &str| doc(&text.replace("\"Membre\"", &format!("\"{name}\"")));
    let (synced, state) = (doc(FIXTURE), renamed(FIXTURE, "Habitués"));
    let listed = edited("control = []", "control = [\"Membre\"]");
    let changes = since((&synced, &doc(&listed)), &state).unwrap();
    assert!(
        matches!(changes[..], [Change::SetDefaults { .. }]),
        "{changes:?}"
    );
    assert_eq!(
        rebase(&state, &changes).unwrap(),
        renamed(&listed, "Habitués")
    );

    let by_both = since((&synced, &renamed(&listed, "Anciens")), &state).unwrap();
    assert!(by_both.iter().any(|change| matches!(
        change,
        Change::Role(RoleChange::Rename { to, .. }) if to.as_str() == "Anciens"
    )));
    assert_eq!(
        rebase(&state, &by_both).unwrap(),
        renamed(&listed, "Anciens")
    );
}

/// F596, X196: a role deleted in the file, which a client put meanwhile in a
/// list and above another role: it leaves the list, which keeps the others or is
/// for the admins alone, and its child goes to its parent.
#[test]
fn a_role_deleted_in_the_file_leaves_what_a_client_wrote_meanwhile() {
    let unquoted = FIXTURE.replace("[\"Raid\"]", "[]");
    let file = without("# Ceux du raid.", "# Les membres.").replace("[\"Raid\"]", "[]");
    let client = unquoted
        .replace("control = []", "control = [\"Raid\"]")
        .replace(
            "name = \"Jeux\"\n",
            "name = \"Jeux\"\nview = [\"Raid\", \"Membre\"]\n",
        );
    let child = "[[roles]]\nid = 66\nname = \"Recrue\"\ncolor = \"gray\"\nparent = \"Raid\"\n\
        rights = []\n\n";
    let client = doc(&client.replace("# Les membres.", &format!("{child}# Les membres.")));
    let changes = since((&doc(&unquoted), &doc(&file)), &client).unwrap();
    let after = rebase(&client, &changes).unwrap();
    let names = |list: &super::super::document::RoleNames| {
        let names = list.as_slice().iter().map(|name| name.as_str().to_owned());
        names.collect::<Vec<_>>()
    };
    let control = after.defaults().allowed.get(ChannelAction::Control);
    assert!(names(control).is_empty());
    let view = &after.categories()[1].own.allowed;
    let view = view.get(ChannelAction::View).own().unwrap();
    assert_eq!(names(view), ["Membre"]);
    let parent = after.roles()[1].settings.parent.as_ref().unwrap();
    assert_eq!(parent.as_str(), "Membre");
}
