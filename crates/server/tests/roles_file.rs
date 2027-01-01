//! The roles of the configuration file (F618), against a real server and a real
//! file: changed there, they are those of the clients; changed by a client, they
//! are written there. A plan says what it opens, and a role is not deleted
//! without `allow_deletions`.

mod common;
mod mirror_common;
mod support;

use common::Client;
use common::roles::{MEMBER, grant, role_id};
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChangeAction, ClientMessage, ConfigText, DeletionPolicy, ErrorCode, RightState, RoleColor,
    RoleEvent, RoleInfo, RoleName, RoleRequest, ServerMessage, ServerRight,
};
use disvoice_server::RunningServer;
use mirror_common::{Paths, channel_block, log_until, mirror_file, start_mirrored};
use support::{rejection, wait_for};

const MODO: &str = "# Les modos.\n[[roles]]\n# Nom.\nname = \"Modo\"\n# Couleur.\ncolor = \"green\"\n\
    # Parent.\nparent = \"Membre\"\n# Droits.\nrights = [\"moderate_voice\"]\n\n";

/// A server whose channel #staff is for « Modo », and its admin.
async fn started(paths: &Paths, admin: &Client) -> (RunningServer, Connection) {
    let staff = channel_block(None, "staff", "text") + "# Qui voit.\nview = [\"Modo\"]\n";
    let text = mirror_file(admin, &staff);
    let first = text.find("[[roles]]\nid = 4").unwrap();
    paths.write(&format!("{}{MODO}{}", &text[..first], &text[first..]));
    let server = start_mirrored(paths).await;
    let address = server.local_addr();
    let chief = admin.connect(address, "chef", None).await.unwrap();
    (server, chief)
}

fn named<'a>(roles: &'a [RoleInfo], name: &str) -> &'a RoleInfo {
    let found = roles.iter().find(|role| role.name.as_str() == name);
    found.unwrap_or_else(|| panic!("no role {name}: {roles:?}"))
}

/// The roles told once one of this name is in them, or is not any more.
async fn roles_until(connection: &mut Connection, name: &str, is_there: bool) -> Vec<RoleInfo> {
    let told = |message: &ServerMessage| match message {
        ServerMessage::Roles(RoleEvent::RolesChanged { roles }) => {
            Some(roles.list.as_slice().to_vec())
        }
        _ => None,
    };
    let wanted = |roles: &Vec<RoleInfo>| {
        let has = roles.iter().any(|role| role.name.as_str() == name);
        has == is_there
    };
    let message = wait_for(connection, |message| {
        told(message).is_some_and(|r| wanted(&r))
    })
    .await;
    told(&message).unwrap()
}

async fn done(connection: &mut Connection, request: RoleRequest) {
    let request = connection
        .send(ClientMessage::Roles(request))
        .await
        .unwrap();
    wait_for(
        connection,
        |message| matches!(message, ServerMessage::Ack { request_id } if *request_id == request),
    )
    .await;
}

/// The block of a role of the file, its comment included.
fn block<'a>(text: &'a str, name: &str) -> &'a str {
    let at = text.find(&format!("name = \"{name}\"")).unwrap();
    let start = text[..at].rfind("[[roles]]").unwrap();
    let end = text[at..].find("\n\n").unwrap();
    &text[start..at + end]
}

/// F618: a role is created, changed and deleted from the file, and the sessions
/// are told at once; who had it keeps it until it goes.
#[tokio::test]
async fn the_roles_of_the_file_are_those_of_the_clients() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    let roles = chief.welcome().server.roles.list.as_slice().to_vec();
    let names: Vec<&str> = roles.iter().map(|role| role.name.as_str()).collect();
    assert_eq!(
        names,
        ["Admin", "Modo", "Membre", "Visiteur", "Tout le monde"]
    );
    let modo = named(&roles, "Modo").id;
    let text = paths.file_until(|text| text.contains("\nid = 5\n")).await;
    assert!(
        block(&text, "Modo").contains("id = 5"),
        "written back: {text}"
    );
    assert!(text.contains("# Les modos."), "{text}");

    let lou = Client::new();
    let mut lou = lou.connect(server.local_addr(), "lou", None).await.unwrap();
    assert!(lou.welcome().server.channels.is_empty());
    let lou_id = lou.welcome().user_id;
    chief.send(grant(lou_id, modo.get())).await.unwrap();
    let sees = |message: &ServerMessage| match message {
        ServerMessage::ViewRefreshed { server } => !server.channels.is_empty(),
        _ => false,
    };
    wait_for(&mut lou, sees).await;

    let changed = text
        .replace("name = \"Modo\"", "name = \"Gardiens\"")
        .replace("[\"Modo\"]", "[\"Gardiens\"]")
        .replace("color = \"green\"", "color = \"pink\"");
    paths.write(&changed);
    let roles = roles_until(&mut lou, "Gardiens", true).await;
    let gardiens = named(&roles, "Gardiens");
    assert_eq!((gardiens.id, gardiens.color), (modo, RoleColor::Pink));

    // Deleted there, with the lists that quoted it: whoever had it is a visitor.
    let gone = changed.replace(block(&changed, "Gardiens"), "");
    let gone = gone.replace("[\"Gardiens\"]", "[]");
    let backups = paths.backups();
    paths.write(&gone);
    roles_until(&mut lou, "Gardiens", false).await;
    assert_eq!(paths.backups(), backups + 1);
    drop(lou);
    server.shutdown().await;
}

/// F618: each setting of a role changed in a client is written in the file,
/// which, read again, says the same.
#[tokio::test]
async fn what_a_client_does_to_the_roles_is_written_in_the_file() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    paths.file_until(|text| text.contains("\nid = 5\n")).await;
    let (modo, member) = (role_id(5), role_id(MEMBER));
    let name = |name: &str| RoleName::new(name).unwrap();
    let create = RoleRequest::CreateRole {
        name: name("Raid"),
        color: RoleColor::Yellow,
        parent_id: modo,
    };
    let rename = RoleRequest::RenameRole {
        role_id: member,
        name: name("Habitués"),
    };
    let color = RoleRequest::SetRoleColor {
        role_id: modo,
        color: RoleColor::Turquoise,
    };
    let right = RoleRequest::SetRoleRight {
        role_id: modo,
        right: ServerRight::ManageGifs,
        state: RightState::Given,
    };
    let parent = RoleRequest::SetRoleParent {
        role_id: role_id(6),
        parent_id: member,
        confirmed: None,
    };
    for request in [create, rename, color, right, parent] {
        done(&mut chief, request).await;
    }
    let text = paths
        .file_until(|text| {
            text.contains("name = \"Raid\"") && !block(text, "Raid").contains("Modo")
        })
        .await;
    assert!(
        block(&text, "Raid").contains("parent = \"Habitués\""),
        "{text}"
    );
    let blocks = block(&text, "Modo");
    for line in [
        "color = \"turquoise\"",
        "parent = \"Habitués\"",
        "rights = [\"moderate_voice\", \"manage_gifs\"]",
    ] {
        assert!(blocks.contains(line), "{line}: {blocks}");
    }
    assert!(!text.contains("\"Membre\""), "{text}");
    let config = chief.get_config().await.unwrap();
    let text = ConfigText::new(text).unwrap();
    let plan = chief.plan_config(text, config.revision).await.unwrap();
    assert!(plan.changes.is_empty(), "{:?}", plan.changes);

    done(
        &mut chief,
        RoleRequest::DeleteRole {
            role_id: role_id(6),
            confirmed: None,
        },
    )
    .await;
    paths.file_until(|text| !text.contains("\"Raid\"")).await;
    server.shutdown().await;
}

/// F89, F618: without `allow_deletions`, the whole TOML is refused and the role
/// stays; the plan said it, and what it opens, without asking anybody (X212).
#[tokio::test]
async fn a_plan_says_what_it_opens_and_deletes() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    let config = chief.get_config().await.unwrap();
    let text = config.toml.as_str();
    let without = text.replace(block(text, "Modo"), "");
    let without = without.replace("[\"Modo\"]", "[\"Membre\"]");
    let without = ConfigText::new(without).unwrap();
    let plan = chief.plan_config(without.clone(), config.revision).await;
    let plan = plan.unwrap().changes;
    let said = |action| {
        let lines = plan.iter().filter(move |change| change.action == action);
        let lines = lines.map(|change| change.summary.as_str().to_owned());
        lines.collect::<Vec<_>>()
    };
    let deleted = ["supprime le rôle « Modo », que personne n'a"];
    assert_eq!(said(ChangeAction::Delete), deleted);
    let opened = ["ouvre #staff à plus de rôles (avant : Modo ; après : Membre)"];
    assert_eq!(said(ChangeAction::Expose), opened);

    let refused = chief
        .apply_config(without.clone(), config.revision, DeletionPolicy::Refuse)
        .await;
    assert_eq!(rejection(refused), ErrorCode::DeletionsNotAllowed);
    assert_eq!(chief.get_config().await.unwrap().revision, config.revision);
    let applied = chief
        .apply_config(without, config.revision, DeletionPolicy::Allow)
        .await
        .unwrap();
    assert_eq!(applied.changes, plan);
    server.shutdown().await;
}

/// X228: a list that quotes a role nobody knows does not stop the server from
/// starting again: the file is left as it is, and the last settings stay.
#[tokio::test]
async fn an_unknown_role_does_not_stop_a_restart() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, chief) = started(&paths, &admin).await;
    drop(chief);
    let text = paths.file_until(|text| text.contains("\nid = 5\n")).await;
    server.shutdown().await;
    let wrong = text.replace("view = [\"Modo\"]", "view = [\"Fantôme\"]");
    let line = 1 + wrong
        .lines()
        .position(|line| line.contains("Fantôme"))
        .unwrap();
    paths.write(&wrong);

    let server = start_mirrored(&paths).await;
    let said = format!("ligne {line} : aucun rôle ne s'appelle « Fantôme »");
    log_until(|line| line.contains(&said)).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let toml = chief.get_config().await.unwrap().toml;
    assert!(toml.as_str().contains("view = [\"Modo\"]"), "{toml}");
    assert_eq!(paths.read(), wrong);
    server.shutdown().await;
}
