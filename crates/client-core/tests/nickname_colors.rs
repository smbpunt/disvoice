//! F617 against a real server: the nickname of someone who wrote and left
//! takes the color of their highest role, and follows each change of it in the
//! messages already on screen.

#![cfg(feature = "audio")]

mod common;

use std::path::Path;
use std::sync::Arc;

use common::{admin_connection, app, free_port, server_with_admins, shown_server, wait};
use disvoice_client_core::app::{AppHandle, AppView, Field, Intent, NamedColor};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{
    ClientMessage, MessageBody, Nickname, Position, RoleColor, RoleEvent, RoleId, RoleInfo,
    RoleName, RoleRequest, RolesView, ServerMessage, UserId,
};
use tokio::sync::watch::Receiver;

/// Bob writes « salut » in the first channel, then leaves.
async fn bob_wrote(port: u16) -> UserId {
    let dir = tempfile::tempdir().expect("temporary folder");
    let (identity, _) = Identity::load_or_create(dir.path()).expect("identity");
    let mut known = KnownServers::load(dir.path()).expect("known servers");
    let request = ConnectRequest {
        address: ServerAddress::new("127.0.0.1", port).expect("address"),
        nickname: Nickname::new("bob").expect("nickname"),
        password: None,
    };
    let bob = connect(&request, &identity, &mut known).await;
    let mut bob = bob.expect("connection");
    let (me, welcome) = (bob.welcome().user_id, &bob.welcome().server);
    let mut channels = welcome.channels.iter();
    let accueil = channels.find(|channel| channel.name.as_str() == "accueil");
    let accueil = accueil.expect("channel").id;
    let body = MessageBody::new("salut").expect("text");
    bob.send_message(accueil, body).await.expect("sent");
    bob.close().await.expect("closed");
    me
}

/// Alice opens the first channel, where she reads what comes from now on.
async fn alice(dir: &Path, port: u16) -> (AppHandle, Receiver<Arc<AppView>>) {
    let app = app(dir).await;
    let mut views = app.views();
    app.send(Intent::OpenAddServer);
    app.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
    app.send(Intent::Edit(Field::Port, port.to_string()));
    app.send(Intent::Edit(Field::Nickname, "alice".into()));
    app.send(Intent::ConfirmAddServer);
    wait(&mut views, "the chat", |view| {
        shown_server(view).is_some_and(|server| server.chat().is_some())
    })
    .await;
    (app, views)
}

/// Color of bob's message, once it is on screen.
fn color(view: &AppView) -> Option<NamedColor> {
    let chat = shown_server(view)?.chat()?;
    let message = chat
        .messages
        .iter()
        .find(|message| message.author == "bob")?;
    message.author_color
}

async fn ask(root: &mut Connection, request: RoleRequest) {
    let request = ClientMessage::Roles(request);
    root.send(request).await.expect("sent");
}

/// Creates a role, above everybody's, and waits for its number.
async fn create(root: &mut Connection, name: &str, color: RoleColor) -> RoleId {
    let known = |roles: &RolesView, name: &str| {
        let mut list = roles.list.as_slice().iter();
        let role: Option<&RoleInfo> = list.find(|role| role.name.as_str() == name);
        role.map(|role| role.id)
    };
    let parent = known(&root.welcome().server.roles, "Tout le monde");
    let request = RoleRequest::CreateRole {
        name: RoleName::new(name).expect("name"),
        color,
        parent_id: parent.expect("everybody's role"),
    };
    ask(root, request).await;
    loop {
        match root.next_message().await.expect("message") {
            ServerMessage::Roles(RoleEvent::RolesChanged { roles }) => {
                if let Some(id) = known(&roles, name) {
                    return id;
                }
            }
            ServerMessage::Error { error, .. } => panic!("refused: {error:?}"),
            _ => {}
        }
    }
}

#[tokio::test]
async fn the_nickname_of_someone_gone_follows_their_roles() {
    let data = tempfile::tempdir().expect("temporary folder");
    let root_dir = tempfile::tempdir().expect("temporary folder");
    let (identity, _) = Identity::load_or_create(root_dir.path()).expect("identity");
    let admins = format!("admins = [\"{}\"]", identity.public_key().to_hex());
    let port = free_port();
    let _server = server_with_admins(port, data.path(), &admins).await;
    let mut root = admin_connection(root_dir.path(), &identity, port).await;
    // The first one created is the highest.
    let raid = create(&mut root, "Raid", RoleColor::Blue).await;
    let friend = create(&mut root, "Ami", RoleColor::Pink).await;
    let dir = tempfile::tempdir().expect("temporary folder");
    let (_app, mut views) = alice(dir.path(), port).await;
    let user_id = bob_wrote(port).await;
    for role_id in [raid, friend] {
        ask(&mut root, RoleRequest::GrantRole { user_id, role_id }).await;
    }

    let steps = [
        (None, "his highest role", NamedColor::Blue),
        (
            Some(RoleRequest::SetRoleColor {
                role_id: raid,
                color: RoleColor::Yellow,
            }),
            "another color",
            NamedColor::Yellow,
        ),
        (
            Some(RoleRequest::MoveRole {
                role_id: friend,
                position: Position(0),
            }),
            "another order",
            NamedColor::Pink,
        ),
        (
            Some(RoleRequest::DeleteRole {
                role_id: friend,
                confirmed: None,
            }),
            "a deleted role",
            NamedColor::Yellow,
        ),
        (
            Some(RoleRequest::SetRoleColor {
                role_id: raid,
                color: RoleColor::Green,
            }),
            "the color of the role that is left",
            NamedColor::Green,
        ),
    ];
    for (request, what, expected) in steps {
        if let Some(request) = request {
            ask(&mut root, request).await;
        }
        wait(&mut views, what, |view| color(view) == Some(expected)).await;
    }
    let visitor = |view: &AppView| {
        let server = shown_server(view)?;
        Some(server.role == "Visiteur")
    };
    assert_eq!(visitor(&views.borrow()), Some(true), "my own role is named");
    ask(
        &mut root,
        RoleRequest::RevokeRole {
            user_id,
            role_id: raid,
        },
    )
    .await;
    wait(&mut views, "the role of the visitors", |view| {
        color(view).is_some_and(|color| color != NamedColor::Green)
    })
    .await;
}
