//! The roles of the file (F618), on each storage: what is created, renamed,
//! moved and deleted, who keeps them, and what the plan says that it shows.

use disvoice_protocol::{ChangeAction, ChannelAction, RoleColor, RoleId, ServerRight, UserId};

use super::*;
use crate::channel_settings::Inherited;
use crate::config::{ConfigDocument, parse, render};
use crate::provisioning::{
    Outcome, ProvisioningError, apply_file, apply_text, plan_text, read_state,
};
use crate::rights::OwnRights;
use crate::rights::fixtures::{MEMBER, id};
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

fn memory() -> MemoryStore {
    seeded(MemoryStore::default())
}

fn sqlite() -> SqliteStore {
    seeded(SqliteStore::open_in_memory().unwrap())
}

/// Gives a role to an identity.
type Give<S> = fn(&mut S, PublicKey, RoleId);

fn give_in_memory(store: &mut MemoryStore, key: PublicKey, role: RoleId) {
    store.give_role(key, role);
}

fn give_in_sqlite(store: &mut SqliteStore, key: PublicKey, role: RoleId) {
    store.add_holder(&key, role, Timestamp(0)).unwrap();
}

const MEMBER_BLOCK: &str = "[[roles]]\nid = 4\nname = \"Membre\"\ncolor = \"blue\"\n\
    parent = \"Tout le monde\"\nrights = [\"see_members\"]\n";

/// The state, with a role « Modo » above « Membre ».
fn with_modo() -> String {
    let modo = "[[roles]]\nname = \"Modo\"\ncolor = \"green\"\nparent = \"Membre\"\n\
        rights = [\"moderate_voice\", \"manage_gifs\"]\n\n";
    edited(MEMBER_BLOCK, &format!("{modo}{MEMBER_BLOCK}"))
}

fn edited(from: &str, to: &str) -> String {
    replaced(&base_toml(), from, to)
}

fn replaced(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from}\n{text}");
    text.replace(from, to)
}

fn apply<S: Store>(
    store: &mut S,
    text: String,
    deletions: DeletionPolicy,
) -> Result<Outcome, ProvisioningError> {
    let backups = tempfile::tempdir().unwrap();
    let mut asked = request(text, revision(store), deletions);
    asked.backup_dir = backups.path().to_path_buf();
    apply_text(store, &network(), &asked)
}

fn plan<S: Store>(store: &S, text: &str) -> Vec<(ChangeAction, String)> {
    let scope = (&network(), crate::files::TotalQuota::Settings);
    let planned = plan_text(store, scope, text, revision(store), Timestamp(0)).unwrap();
    let changes = planned.changes.into_iter();
    let lines = changes.map(|change| (change.action, change.summary.as_str().to_owned()));
    lines.collect()
}

fn state<S: Store>(store: &S) -> ConfigDocument {
    read_state(store, &network()).unwrap()
}

/// Names of the roles, the highest first, each with its identifier.
fn names(document: &ConfigDocument) -> Vec<(u64, String)> {
    let roles = document.roles().iter();
    let named = roles.map(|role| (role.id.unwrap().get(), role.name.to_string()));
    named.collect()
}

/// Names that the list of `[defaults]` for this action quotes.
fn listed(document: &ConfigDocument, action: ChannelAction) -> Vec<String> {
    let list = document.defaults().allowed.get(action).as_slice();
    list.iter().map(|name| name.to_string()).collect()
}

/// F618: a role of the file is created where its block is, with its color, its
/// parent and its rights, and its identifier is told back.
fn a_block_creates_a_role<S: Store>(mut store: S) {
    let text = replaced(&with_modo(), "control = []", "control = [\"modo\"]");
    let lines = plan(&store, &text);
    assert_eq!(lines[0].0, ChangeAction::Create);
    assert!(lines[0].1.starts_with("crée le rôle « Modo »"), "{lines:?}");
    let applied = apply(&mut store, text, DeletionPolicy::Refuse).unwrap();
    let after = state(&store);
    let expected = [
        (1, "Admin"),
        (5, "Modo"),
        (4, "Membre"),
        (2, "Visiteur"),
        (3, "Tout le monde"),
    ];
    assert_eq!(
        names(&after),
        expected.map(|(id, name)| (id, name.to_owned()))
    );
    let modo = &after.roles()[1].settings;
    assert_eq!(modo.color, RoleColor::Green);
    assert_eq!(modo.parent.as_ref().unwrap().as_str(), "Membre");
    let rights = [ServerRight::ModerateVoice, ServerRight::ManageGifs];
    assert_eq!(modo.rights, OwnRights::of(&rights));
    assert_eq!(listed(&after, ChannelAction::Control), ["Modo"]);
    assert!(applied.effects.rights.is_some(), "the sessions are told");
    assert_eq!(parse(&render(&after)).unwrap(), after);
}

#[test]
fn a_block_creates_a_role_in_memory() {
    a_block_creates_a_role(memory());
}

#[test]
fn a_block_creates_a_role_in_sqlite() {
    a_block_creates_a_role(sqlite());
}

/// F89, F618: a role that leaves the file needs `allow_deletions`. Its children
/// then go to its parent, and whoever had it loses it (F596).
fn a_role_is_only_deleted_when_allowed<S: Store>(mut store: S, give: Give<S>) {
    let raid = "[[roles]]\nname = \"Raid\"\ncolor = \"pink\"\nparent = \"Modo\"\nrights = []\n\n";
    let text = replaced(
        &with_modo(),
        "[[roles]]\nname = \"Modo\"",
        &format!("{raid}[[roles]]\nname = \"Modo\""),
    );
    apply(&mut store, text, DeletionPolicy::Refuse).unwrap();
    let before = state(&store);
    let modo = before.roles()[2].id.unwrap();
    assert_eq!(before.roles()[2].name.as_str(), "Modo");
    give(&mut store, admin(), modo);
    let without = render(&before);
    let start = without.find("name = \"Modo\"").unwrap();
    let start = without[..start].rfind("[[roles]]").unwrap();
    let end = start + 1 + without[start + 1..].find("[[roles]]").unwrap();
    let without = format!("{}{}", &without[..start], &without[end..]);
    let without = replaced(&without, "parent = \"Modo\"", "parent = \"Membre\"");

    let lines = plan(&store, &without);
    let deletion = (
        ChangeAction::Delete,
        "supprime le rôle « Modo », retiré à 1 membre".to_owned(),
    );
    assert!(lines.contains(&deletion), "{lines:?}");
    let refused = apply(&mut store, without.clone(), DeletionPolicy::Refuse);
    assert!(matches!(
        refused,
        Err(ProvisioningError::DeletionsNotAllowed)
    ));
    assert_eq!(state(&store), before);

    apply(&mut store, without, DeletionPolicy::Allow).unwrap();
    let after = state(&store);
    assert!(after.roles().iter().all(|role| role.id != Some(modo)));
    assert_eq!(
        after.roles()[1].settings.parent.as_ref().unwrap().as_str(),
        "Membre"
    );
    let holder = UserId::new(1).unwrap();
    assert!(!store.roles_now().unwrap().holds(holder, modo));
    assert!(
        store
            .roles_now()
            .unwrap()
            .powers_of(holder)
            .unwrap()
            .is_admin()
    );
}

#[test]
fn a_role_is_only_deleted_when_allowed_in_memory() {
    a_role_is_only_deleted_when_allowed(memory(), give_in_memory);
}

#[test]
fn a_role_is_only_deleted_when_allowed_in_sqlite() {
    a_role_is_only_deleted_when_allowed(sqlite(), give_in_sqlite);
}

/// A block without identifier, as in a file written by hand, is the role of
/// this name: whoever has it keeps it.
fn a_hand_written_file_keeps_the_holders<S: Store>(mut store: S, give: Give<S>) {
    give(&mut store, admin(), id(MEMBER));
    let text = edited(
        "id = 4\nname = \"Membre\"\ncolor = \"blue\"",
        "name = \"membre\"\ncolor = \"pink\"",
    );
    let applied = apply(&mut store, text, DeletionPolicy::Refuse).unwrap();
    assert_eq!(applied.changes.len(), 2, "{}", applied.summary);
    let after = state(&store);
    assert_eq!(names(&after)[1], (4, "membre".to_owned()));
    assert_eq!(listed(&after, ChannelAction::View), ["membre"]);
    let roles = store.roles_now().unwrap();
    assert!(roles.holds(UserId::new(1).unwrap(), id(MEMBER)));
}

#[test]
fn a_hand_written_file_keeps_the_holders_in_memory() {
    a_hand_written_file_keeps_the_holders(memory(), give_in_memory);
}

#[test]
fn a_hand_written_file_keeps_the_holders_in_sqlite() {
    a_hand_written_file_keeps_the_holders(sqlite(), give_in_sqlite);
}

/// Two roles exchange their names, and a third one takes a name that is let go:
/// names are unique at the end, not in between.
fn names_are_exchanged<S: Store>(mut store: S) {
    apply(&mut store, with_modo(), DeletionPolicy::Refuse).unwrap();
    let text = render(&state(&store));
    let text = text
        .replace("\"Membre\"", "\"?\"")
        .replace("\"Modo\"", "\"Membre\"");
    let text = text.replace("\"?\"", "\"Modo\"");
    let changes = apply(&mut store, text, DeletionPolicy::Refuse).unwrap();
    assert_eq!(changes.changes.len(), 2, "{}", changes.summary);
    let after = state(&store);
    assert_eq!(
        names(&after)[1..3],
        [(5, "Membre".to_owned()), (4, "Modo".to_owned())]
    );
    // The same role still opens the channels, under its new name.
    assert_eq!(listed(&after, ChannelAction::View), ["Modo"]);

    let text = replaced(&render(&after), "name = \"Membre\"", "name = \"Anciens\"");
    let new =
        "[[roles]]\nname = \"Membre\"\ncolor = \"gray\"\nparent = \"Anciens\"\nrights = []\n\n";
    let first = text.find("# Rôle.\n[[roles]]").unwrap();
    let second = first + 1 + text[first + 1..].find("# Rôle.\n[[roles]]").unwrap();
    let text = format!("{}{new}{}", &text[..second], &text[second..]);
    apply(&mut store, text, DeletionPolicy::Refuse).unwrap();
    let after = state(&store);
    assert_eq!(
        names(&after)[1..3],
        [(6, "Membre".to_owned()), (5, "Anciens".to_owned())]
    );
}

#[test]
fn names_are_exchanged_in_memory() {
    names_are_exchanged(memory());
}

#[test]
fn names_are_exchanged_in_sqlite() {
    names_are_exchanged(sqlite());
}

/// A role takes the name of one that goes: what quotes this name is for it.
fn the_name_of_a_deleted_role_is_taken<S: Store>(mut store: S) {
    let text = replaced(&with_modo(), "control = []", "control = [\"Modo\"]");
    apply(&mut store, text, DeletionPolicy::Refuse).unwrap();
    let text = render(&state(&store));
    let modo = text.find("# Rôle.\n[[roles]]\n").unwrap() + 1;
    let modo = modo + text[modo..].find("# Rôle.\n[[roles]]\n").unwrap();
    let member = modo + 1 + text[modo + 1..].find("# Rôle.\n[[roles]]\n").unwrap();
    assert!(text[modo..member].contains("name = \"Modo\""));
    let text = format!("{}{}", &text[..modo], &text[member..]);
    let text = text.replace("\"Membre\"", "\"Modo\"");
    apply(&mut store, text, DeletionPolicy::Allow).unwrap();
    let after = state(&store);
    assert_eq!(names(&after)[1], (4, "Modo".to_owned()));
    assert_eq!(listed(&after, ChannelAction::Control), ["Modo"]);
    assert_eq!(listed(&after, ChannelAction::View), ["Modo"]);
}

#[test]
fn the_name_of_a_deleted_role_is_taken_in_memory() {
    the_name_of_a_deleted_role_is_taken(memory());
}

#[test]
fn the_name_of_a_deleted_role_is_taken_in_sqlite() {
    the_name_of_a_deleted_role_is_taken(sqlite());
}

/// Lines of the plan that show a channel to more roles.
fn exposed<S: Store>(store: &S, text: &str) -> Vec<String> {
    let lines = plan(store, text).into_iter();
    let exposed = lines.filter(|(action, _)| *action == ChangeAction::Expose);
    exposed.map(|(_, line)| line).collect()
}

/// X212, F618: nobody is asked, the plan says each channel that more roles see,
/// whoever has them, whatever shows it: its list, that of its category, that of
/// the server, or the parent of a role.
fn a_plan_says_what_it_shows<S: Store>(mut store: S) {
    let open = replaced(
        &base_toml(),
        "name = \"accueil\"\n",
        "name = \"accueil\"\nview = [\"Tout le monde\"]\n",
    );
    assert_eq!(
        exposed(&store, &open),
        ["ouvre #accueil à plus de rôles (avant : Membre ; après : Tout le monde)"]
    );
    // Created, a role opens nothing by itself, nor does what it is given to.
    assert!(exposed(&store, &with_modo()).is_empty());
    let created = "[[channels]]\nname = \"neuf\"\ntype = \"text\"\nview = [\"Tout le monde\"]\n";
    assert!(exposed(&store, &format!("{}{created}", base_toml())).is_empty());
    assert!(exposed(&store, &edited("view = [\"Membre\"]", "view = []")).is_empty());

    // The category is for « Modo », and « Raid » is under everybody.
    let raid =
        "[[roles]]\nname = \"Raid\"\ncolor = \"pink\"\nparent = \"Tout le monde\"\nrights = []\n\n";
    let text = replaced(
        &with_modo(),
        "[[roles]]\nname = \"Modo\"",
        &format!("{raid}[[roles]]\nname = \"Modo\""),
    );
    let text = replaced(
        &text,
        "name = \"Général\"\n",
        "name = \"Général\"\nview = [\"Modo\"]\n",
    );
    apply(&mut store, text, DeletionPolicy::Refuse).unwrap();
    let now = render(&state(&store));
    let start = now.find("name = \"Raid\"").unwrap();
    let under_modo = now[start..].replacen("parent = \"Tout le monde\"", "parent = \"Modo\"", 1);
    assert_eq!(
        exposed(&store, &format!("{}{under_modo}", &now[..start])),
        [
            "ouvre #accueil à plus de rôles (avant : Modo, Membre ; après : Raid, Modo, Membre)",
            "ouvre #salon à plus de rôles (avant : Modo ; après : Raid, Modo)",
            "ouvre #discussion à plus de rôles (avant : Modo ; après : Raid, Modo)",
        ]
    );
}

#[test]
fn a_plan_says_what_it_shows_in_memory() {
    a_plan_says_what_it_shows(memory());
}

#[test]
fn a_plan_says_what_it_shows_in_sqlite() {
    a_plan_says_what_it_shows(sqlite());
}

/// An identifier that no role has, and a role that would change its kind, are
/// refused with the line of their block.
fn an_unknown_role_identifier_is_refused<S: Store>(store: S) {
    let custom = "id = 4\nname = \"Membre\"";
    let text = edited(custom, "id = 99\nname = \"Membre\"");
    let kind = replaced(
        &edited("id = 2\nname = \"Visiteur\"", "id = 4\nname = \"Visiteur\""),
        custom,
        "id = 2\nname = \"Membre\"",
    );
    let first_line = |text: &str, line: &str| {
        let start = text.find(line).unwrap();
        u32::try_from(text[..start].matches('\n').count() + 1).unwrap()
    };
    for (text, wrong) in [(text, "id = 99"), (kind, "id = 2\nname = \"Membre\"")] {
        let scope = (&network(), crate::files::TotalQuota::Settings);
        let planned = plan_text(&store, scope, &text, revision(&store), Timestamp(0));
        match planned {
            Err(ProvisioningError::Invalid { line, .. }) => {
                assert_eq!(line, Some(first_line(&text, wrong)));
            }
            other => panic!("refusal expected: {other:?}"),
        }
    }
}

#[test]
fn an_unknown_role_identifier_is_refused_in_memory() {
    an_unknown_role_identifier_is_refused(memory());
}

#[test]
fn an_unknown_role_identifier_is_refused_in_sqlite() {
    an_unknown_role_identifier_is_refused(sqlite());
}

/// F618: a role renamed in a client while the file changed a list that quotes
/// it: the list of the file is that of the same role.
fn a_client_renames_while_the_file_changes<S: Store>(mut store: S) {
    let synced = state(&store);
    let mut roles = store.roles_now().unwrap().list().to_vec();
    for role in roles.iter_mut().filter(|role| role.id == id(MEMBER)) {
        role.name = disvoice_protocol::RoleName::new("Habitués").unwrap();
    }
    store.save_roles(&roles).unwrap();

    let text = render(&synced).replace("mention_everyone = []", "mention_everyone = [\"Membre\"]");
    let file = parse(&text).unwrap();
    let stamp = Stamp {
        now: Timestamp(1),
        author: None,
    };
    let applied = apply_file(
        &mut store,
        (&synced, &file),
        |changes, _| Ok(changes),
        stamp,
        std::path::Path::new(""),
    );
    applied.unwrap();
    let after = state(&store);
    assert_eq!(names(&after)[1], (4, "Habitués".to_owned()));
    assert_eq!(listed(&after, ChannelAction::MentionEveryone), ["Habitués"]);
    assert_eq!(listed(&after, ChannelAction::View), ["Habitués"]);
    let accueil = &after.channels()[0].settings.own;
    assert_eq!(accueil.allowed.get(ChannelAction::View), &Inherited::Follow);
}

#[test]
fn a_client_renames_while_the_file_changes_in_memory() {
    a_client_renames_while_the_file_changes(memory());
}

#[test]
fn a_client_renames_while_the_file_changes_in_sqlite() {
    a_client_renames_while_the_file_changes(sqlite());
}

/// A large server opened at once: fifty lines, then how many others, so that the
/// answer fits in a message.
fn a_plan_that_opens_everything_stays_short<S: Store>(mut store: S) {
    for index in 0..60 {
        let draft = crate::channel_settings::fixtures::full_draft(
            &format!("canal-{index}"),
            crate::channel_settings::OwnSettings::default(),
        );
        let position = disvoice_protocol::Position(index + 1);
        let draft = crate::layout::ChannelDraft { position, ..draft };
        store.insert_channel(&draft).unwrap();
    }
    let text = render(&state(&store));
    let text = replaced(
        &text,
        "\nview = [\"Membre\"]\n",
        "\nview = [\"Tout le monde\"]\n",
    );
    let lines = exposed(&store, &text);
    assert_eq!(lines.len(), 51);
    assert_eq!(lines[50], "ouvre aussi 13 autres canaux à plus de rôles");
}

#[test]
fn a_plan_that_opens_everything_stays_short_in_memory() {
    a_plan_that_opens_everything_stays_short(memory());
}

#[test]
fn a_plan_that_opens_everything_stays_short_in_sqlite() {
    a_plan_that_opens_everything_stays_short(sqlite());
}
