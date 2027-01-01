//! Watched mirror file, against a real server and a real file:
//! edit applied live (F81), invalid file ignored (F82),
//! client change rewritten (F80), deletion after backup
//! (F83, F84), network at restart only (F79).

mod common;
mod mirror_common;
mod support;

use common::Client;
use common::roles::{MEMBER, grant, role_id};
use common::settings::{Whom, allow};
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelAction, ChannelId, ChannelName, ChannelType, ClientMessage, RoleName, RoleRequest,
    ServerMessage, SettingState, SettingsEvent, SettingsRequest, SettingsScope,
};
use disvoice_server::RunningServer;
use mirror_common::{
    Paths, SETTLE, channel_block, layout_until, log_until, mirror_file, names, start_mirrored,
};
use support::wait_for;

/// Server created from a file that describes #accueil, and the session of
/// its admin; the server wrote the identifier of #accueil.
async fn started(paths: &Paths, admin: &Client) -> (RunningServer, Connection) {
    paths.write(&mirror_file(admin, &channel_block(None, "accueil", "text")));
    let server = start_mirrored(paths).await;
    let chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    (server, chief)
}

/// File as rewritten at startup: #accueil carries id 1.
fn synced_file(admin: &Client, extra: &str) -> String {
    mirror_file(admin, &(channel_block(Some(1), "accueil", "text") + extra))
}

/// F81: an edit of the file is applied live and seen by a connected
/// client; F80: the identifier of a channel created by the file is written into it.
#[tokio::test]
async fn an_edit_of_the_file_is_applied_live() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    let text = paths.file_until(|text| text.contains("id = 1")).await;
    assert!(text.contains("# Notes de l'admin, à garder."), "{text}");
    let renamed = synced_file(&admin, "").replace("name = \"accueil\"", "name = \"bienvenue\"")
        + &channel_block(None, "neuf", "voice");
    paths.write(&renamed);
    let channels = layout_until(&mut chief, |channels| names(channels).contains(&"neuf")).await;
    assert_eq!(names(&channels), ["bienvenue", "neuf"]);
    assert_eq!(
        channels[0].id,
        ChannelId::new(1).unwrap(),
        "renamed, not recreated"
    );
    let written = paths.file_until(|text| text.contains("id = 2")).await;
    assert!(written.contains("# Le canal neuf."), "{written}");
    assert!(written.contains("# Notes de l'admin, à garder."));
    server.shutdown().await;
}

/// F82: an invalid file is ignored, and never overwritten, even when a
/// client changes the configuration.
#[tokio::test]
async fn an_invalid_file_is_ignored_and_left_intact() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    paths.file_until(|text| text.contains("id = 1")).await;
    let before = chief.get_config().await.unwrap();
    let invalid = synced_file(&admin, "").replace("type = \"text\"", "type = \"vidéo\"");
    paths.write(&invalid);
    // Clear error in the logs: the file, the line and the reason.
    let file = paths.file.display().to_string();
    let line = log_until(|line| line.contains(&file) && line.contains("invalid")).await;
    assert!(line.contains("ERROR"), "{line}");
    let wrong = invalid
        .lines()
        .position(|line| line.contains("vidéo"))
        .map(|index| index + 1)
        .unwrap();
    assert!(line.contains(&format!("ligne {wrong} :")), "{line}");
    assert!(line.contains("« type »"), "{line}");
    tokio::time::sleep(SETTLE).await;
    assert_eq!(chief.get_config().await.unwrap().revision, before.revision);
    let name = ChannelName::new("pendant").unwrap();
    chief
        .create_channel(None, name, ChannelType::Text)
        .await
        .unwrap();
    tokio::time::sleep(SETTLE).await;
    assert_eq!(paths.read(), invalid);
    server.shutdown().await;
    assert_eq!(paths.read(), invalid, "intact after shutdown");
}

/// F80: a change made from a client rewrites the file, without
/// losing the comments.
#[tokio::test]
async fn a_client_change_is_written_back_with_comments_kept() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    paths.file_until(|text| text.contains("id = 1")).await;
    let accueil = ChannelId::new(1).unwrap();
    let name = ChannelName::new("hall").unwrap();
    chief.rename_channel(accueil, name).await.unwrap();
    let name = ChannelName::new("créé par le client").unwrap();
    chief
        .create_channel(None, name, ChannelType::Voice)
        .await
        .unwrap();
    let text = paths
        .file_until(|text| text.contains("créé par le client"))
        .await;
    assert!(text.contains("name = \"hall\""), "{text}");
    assert!(
        text.contains("# Le canal accueil."),
        "comment kept:\n{text}"
    );
    assert!(text.contains("# Notes de l'admin, à garder."));
    assert!(
        text.contains("id = 2"),
        "created channel identifier:\n{text}"
    );
    server.shutdown().await;
}

/// F83, F84: a channel removed from the file is deleted, after a backup
/// of the database.
#[tokio::test]
async fn a_removed_channel_is_deleted_after_a_backup() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    paths.write(&synced_file(
        &admin,
        &channel_block(None, "éphémère", "text"),
    ));
    paths.file_until(|text| text.contains("id = 2")).await;
    assert_eq!(paths.backups(), 0);
    paths.write(&synced_file(&admin, ""));
    let channels = layout_until(&mut chief, |channels| channels.len() == 1).await;
    assert_eq!(names(&channels), ["accueil"]);
    assert_eq!(paths.backups(), 1);
    // The backup is indicated in the logs.
    let backups = paths.data.join("backups").display().to_string();
    log_until(|line| line.contains("database backed up") && line.contains(&backups)).await;
    server.shutdown().await;
}

/// F79: a port change is reported without live effect; the rest of
/// the same edit is applied, and the file keeps the new port.
#[tokio::test]
async fn a_port_change_has_no_live_effect() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    paths.file_until(|text| text.contains("id = 1")).await;
    let edited = synced_file(&admin, "")
        .replace("websocket_port = 0", "websocket_port = 1")
        .replace("name = \"accueil\"", "name = \"bienvenue\"");
    paths.write(&edited);
    layout_until(&mut chief, |channels| names(channels) == ["bienvenue"]).await;
    let file = paths.file.display().to_string();
    let line = log_until(|line| line.contains("[network]") && line.contains(&file)).await;
    assert!(line.contains("restart"), "{line}");
    let other = Client::new()
        .connect(server.local_addr(), "autre", None)
        .await
        .expect("still listening on the same port");
    drop(other);
    tokio::time::sleep(SETTLE).await;
    assert_eq!(paths.read(), edited);
    server.shutdown().await;
}

/// A client creates a channel while the file is invalid: once
/// the file is fixed, its changes are applied and the client's channel
/// stays, rewritten into the file.
#[tokio::test]
async fn a_client_change_made_while_the_file_was_invalid_survives() {
    let (paths, admin) = (Paths::new(), Client::new());
    let (server, mut chief) = started(&paths, &admin).await;
    paths.file_until(|text| text.contains("id = 1")).await;
    paths.write(&synced_file(&admin, "").replace("max_users = 20", "max_users = zéro"));
    tokio::time::sleep(SETTLE).await;
    let name = ChannelName::new("du client").unwrap();
    chief
        .create_channel(None, name, ChannelType::Text)
        .await
        .unwrap();
    layout_until(&mut chief, |channels| {
        names(channels).contains(&"du client")
    })
    .await;
    let fixed = synced_file(&admin, "").replace("name = \"accueil\"", "name = \"corrigé\"");
    paths.write(&fixed);
    let channels = layout_until(&mut chief, |channels| names(channels).contains(&"corrigé")).await;
    assert_eq!(names(&channels), ["corrigé", "du client"]);
    let text = paths.file_until(|text| text.contains("du client")).await;
    assert!(text.contains("name = \"corrigé\""), "{text}");
    server.shutdown().await;
}

/// F119: the sharing right set from a client is rewritten into the
/// file, comments kept; set in the file, it is applied live.
/// The `share` field survives a rewrite for another reason.
#[tokio::test]
async fn the_share_right_follows_between_the_file_and_the_clients() {
    let (paths, admin) = (Paths::new(), Client::new());
    paths.write(&mirror_file(&admin, &channel_block(None, "salon", "voice")));
    let server = start_mirrored(&paths).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    paths.file_until(|text| text.contains("id = 1")).await;
    let salon = ChannelId::new(1).unwrap();
    chief
        .set_channel_setting(salon, allow(ChannelAction::Share, Whom::Admins))
        .await
        .unwrap();
    let text = paths.file_until(|text| text.contains("share = []")).await;
    assert!(text.contains("# Le canal salon."), "{text}");
    let name = ChannelName::new("autre").unwrap();
    chief
        .create_channel(None, name, ChannelType::Text)
        .await
        .unwrap();
    let text = paths.file_until(|text| text.contains("autre")).await;
    assert!(text.contains("share = []"), "share lost:\n{text}");

    let members = Whom::Members.in_file();
    paths.write(&text.replace("share = []", &format!("share = {members}")));
    let shared = |message: &ServerMessage| {
        let ServerMessage::Settings(SettingsEvent::Settings { settings, .. }) = message else {
            return false;
        };
        let mut lists = settings.allowed.as_slice().iter();
        let share = lists.find(|list| list.action == ChannelAction::Share);
        match &share.unwrap().roles.state {
            SettingState::Own { value, .. } => value.as_slice() == [role_id(MEMBER)],
            SettingState::Followed(_) => false,
        }
    };
    let changed = ServerMessage::Settings(SettingsEvent::SettingsChanged);
    // Those of the two gestures above come first: asked again at each one.
    loop {
        let told = wait_for(&mut chief, |message| *message == changed || shared(message)).await;
        if shared(&told) {
            break;
        }
        let scope = SettingsScope::Channel { channel_id: salon };
        let fetch = ClientMessage::Settings(SettingsRequest::FetchSettings { scope });
        chief.send(fetch).await.unwrap();
    }
    server.shutdown().await;
}

/// F611: the lists of the file name the roles; a renamed role is renamed in
/// them, and nothing else changes. A list written with another case is the
/// same.
#[tokio::test]
async fn a_renamed_role_is_renamed_in_the_lists() {
    let (paths, admin) = (Paths::new(), Client::new());
    let closed = channel_block(None, "fermé", "text") + "view = [\"membre\"] # eux\n";
    paths.write(&mirror_file(&admin, &closed));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let before = paths.file_until(|text| text.contains("id = ")).await;
    let rename = ClientMessage::Roles(RoleRequest::RenameRole {
        role_id: role_id(MEMBER),
        name: RoleName::new("Habitué").unwrap(),
    });
    chief.send(rename).await.unwrap();
    let after = paths.file_until(|text| text.contains("Habitué")).await;
    let expected = before.replace("[\"membre\"]", "[\"Habitué\"]");
    assert_eq!(after, expected.replace("\"Membre\"", "\"Habitué\""));
    assert!(after.contains("view = [\"Habitué\"] # eux"), "{after}");
    let sees = member_sees(&mut chief, address).await;
    assert_eq!(sees, [false, true], "the list is still that of the role");
    server.shutdown().await;
}

/// Does someone see a channel without the role « Membre », then with it?
async fn member_sees(chief: &mut Connection, server: std::net::SocketAddr) -> [bool; 2] {
    let member = Client::new();
    let mut alice = member.connect(server, "alice", None).await.unwrap();
    let before = !alice.welcome().server.channels.is_empty();
    let user_id = alice.welcome().user_id;
    chief.send(grant(user_id, MEMBER)).await.unwrap();
    let is_view = |message: &ServerMessage| matches!(message, ServerMessage::ViewRefreshed { .. });
    match wait_for(&mut alice, is_view).await {
        ServerMessage::ViewRefreshed { server } => [before, !server.channels.is_empty()],
        other => panic!("view_refreshed expected, got {other:?}"),
    }
}
