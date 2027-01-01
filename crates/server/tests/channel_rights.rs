//! What someone who is not an admin sees and does in the channels, against a
//! real server: a newcomer on a new server (F597), and whoever manages the
//! channels (F599).

mod common;
mod files_common;
mod last_seen_common;
mod profile_common;
mod raw_common;
mod role_common;
mod storage_common;

use common::Client;
use common::roles::{MEMBER, grant};
use common::settings::{STARTING_DEFAULTS, allow_roles, set};
use disvoice_protocol::{
    CategoryId, ChannelAction, ChannelId, ChannelInfo, ChannelName, ChannelType, ClientMessage,
    ErrorCode, Position, SelfVoice, ServerMessage, ServerRight, SettingsScope, Status,
};
use disvoice_server::{Config, DEFAULT_CONFIG};
use files_common::{Session, file};
use last_seen_common::World;
use role_common::{FIRST_CREATED, revoke};

/// A world whose file is this one, with an admin, on free ports.
async fn world(text: &str) -> World {
    let admin = Client::new();
    let key = admin.identity.public_key().to_hex();
    let text = text
        .replace("admins = []", &format!("admins = [\"{key}\"]"))
        .replace("bind_address = \"0.0.0.0\"", "bind_address = \"127.0.0.1\"")
        .replace("websocket_port = 7443", "websocket_port = 0")
        .replace("audio_port = 7444", "audio_port = 0");
    let config = Config::from_toml(&text).unwrap();
    World::open_with(config, admin, tempfile::tempdir().unwrap()).await
}

fn names(channels: &[ChannelInfo]) -> Vec<&str> {
    let names = channels.iter().map(|channel| channel.name.as_str());
    names.collect()
}

/// Sends a text there.
async fn writes(session: &mut Session, channel: ChannelId) -> Result<(), ErrorCode> {
    session.send(channel, Some("bonjour"), &[]).await.map(drop)
}

/// Goes there, and leaves.
async fn joins(session: &mut Session, channel_id: ChannelId) -> Result<(), ErrorCode> {
    let request = ClientMessage::JoinVoice {
        channel_id,
        self_voice: SelfVoice::Open,
    };
    session.ask(request).await.0?;
    session.ask(ClientMessage::LeaveVoice).await.0
}

/// F597, D68: on a new server, a newcomer sees « accueil » alone, writes
/// there, and nothing else; « Membre » opens the rest, action by action, but
/// for what is the admins'.
#[tokio::test]
async fn a_newcomer_only_has_the_welcome_channel() {
    use ChannelAction::{Control, MentionEveryone, View, Write};
    let mut world = world(DEFAULT_CONFIG).await;
    let mut newcomer = world.enter(&Client::new(), "alice", Status::Online).await;
    assert_eq!(names(&newcomer.server.channels), ["accueil"]);
    assert!(newcomer.server.categories.is_empty());
    let can = newcomer.server.channels[0].can;
    assert_eq!(can.iter().collect::<Vec<_>>(), [View, Write]);
    let admin = &world.admin;
    let [welcome, chat, voice] = ["accueil", "discussion", "Salon vocal"].map(|n| admin.channel(n));
    assert_eq!(writes(&mut newcomer, welcome).await, Ok(()));
    let refused = newcomer.begin(welcome, file("a.txt", 4)).await;
    assert_eq!(refused, Err(ErrorCode::FilesNotAllowed));
    let hidden = Err(ErrorCode::NotFound);
    assert_eq!(writes(&mut newcomer, chat).await, hidden);
    assert_eq!(joins(&mut newcomer, voice).await, hidden);

    world.does(grant(newcomer.user_id, MEMBER)).await;
    let refreshed =
        |message: &ServerMessage| matches!(message, ServerMessage::ViewRefreshed { .. });
    let ServerMessage::ViewRefreshed { server } = newcomer.wait_for(refreshed).await else {
        panic!("view_refreshed expected");
    };
    let all = ["accueil", "discussion", "Salon vocal", "Partie en cours"];
    assert_eq!(names(&server.channels), all);
    for channel in &server.channels {
        let refused: Vec<_> = ChannelAction::ALL
            .into_iter()
            .filter(|action| action.exists_in(channel.kind.channel_type()))
            .filter(|action| !channel.can.contains(*action))
            .collect();
        let admins: &[_] = match channel.kind.channel_type() {
            ChannelType::Text => &[MentionEveryone],
            ChannelType::Voice => &[MentionEveryone, Control],
        };
        assert_eq!(refused, admins, "{:?}", channel.name);
    }
    assert_eq!(writes(&mut newcomer, chat).await, Ok(()));
    assert_eq!(joins(&mut newcomer, voice).await, Ok(()));
    assert!(newcomer.begin(chat, file("a.txt", 4)).await.is_ok());

    world.does(revoke(newcomer.user_id, MEMBER)).await;
    newcomer.wait_for(refreshed).await;
    assert_eq!(writes(&mut newcomer, chat).await, hidden);
    world.server.shutdown().await;
}

/// « Tous » is open to everyone, « Membres » to the members, and « Mixte »
/// holds a channel that only the admins see.
fn places() -> String {
    format!(
        "config_version = 3\nname = \"Lieux\"\nmax_users = 20\nadmins = []\n{STARTING_DEFAULTS}\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[categories]]\nname = \"Tous\"\nview = [\"Tout le monde\"]\n\
         [[categories.channels]]\nname = \"ouvert\"\ntype = \"text\"\n\
         [[categories]]\nname = \"Gérants\"\nview = [\"Membre\"]\n\
         [[categories.channels]]\nname = \"bureau\"\ntype = \"text\"\n\
         [[categories]]\nname = \"Mixte\"\n\
         [[categories.channels]]\nname = \"membres\"\ntype = \"text\"\n\
         [[categories.channels]]\nname = \"caché\"\ntype = \"text\"\nview = []\n\
         [[categories]]\nname = \"Secrets\"\nview = []\n"
    )
}

/// F599: whoever manages the channels opens none of them: each move, each
/// deletion that would is refused with its reason, and does nothing. An admin
/// does it, once they agreed to what opens.
#[tokio::test]
async fn whoever_manages_the_channels_opens_none() {
    let mut world = world(&places()).await;
    let mut manager = world
        .holder(FIRST_CREATED, &[ServerRight::ManageChannels])
        .await;
    world.does(grant(manager.user_id, MEMBER)).await;
    let admin = &mut world.admin;
    let category = |name: &str| -> CategoryId {
        let mut all = admin.server.categories.iter();
        all.find(|found| found.name.as_str() == name).unwrap().id
    };
    let [all, offices, mixed, secrets] = ["Tous", "Gérants", "Mixte", "Secrets"].map(category);
    let [open, office, members] = ["ouvert", "bureau", "membres"].map(|n| admin.channel(n));
    let scope = SettingsScope::Category {
        category_id: offices,
    };
    let managers = allow_roles(ChannelAction::View, &[FIRST_CREATED]);
    admin.agree(set(scope, managers)).await;
    let move_to = |channel_id, category_id| ClientMessage::MoveChannel {
        channel_id,
        category_id,
        position: Position(0),
        confirmed: None,
    };
    let create = |category_id| ClientMessage::CreateChannel {
        category_id,
        name: ChannelName::new("nouveau").unwrap(),
        channel_type: ChannelType::Text,
    };
    let delete = |category_id| ClientMessage::DeleteCategory {
        category_id,
        confirmed: None,
    };
    let refusals = [
        (move_to(members, Some(all)), ErrorCode::ChannelWouldOpen),
        (move_to(office, Some(mixed)), ErrorCode::ChannelWouldOpen),
        (move_to(office, None), ErrorCode::ChannelWouldOpen),
        (delete(offices), ErrorCode::ChannelWouldOpen),
        (delete(mixed), ErrorCode::HoldsHiddenChannel),
        // What one does not see does not exist.
        (create(Some(secrets)), ErrorCode::NotFound),
        (delete(secrets), ErrorCode::NotFound),
    ];
    for (request, code) in &refusals {
        let answer = manager.ask(request.clone()).await.0;
        assert_eq!(answer, Err(code.clone()), "{request:?}");
    }
    // Closing one is theirs, as long as they still see it.
    manager.ask(move_to(open, Some(mixed))).await.0.unwrap();
    manager.ask(create(Some(mixed))).await.0.unwrap();
    for (rank, (request, _)) in refusals.into_iter().enumerate() {
        // The third and the fourth find the office already shown; the last one
        // holds the channel just created there.
        if [0, 1, 6].contains(&rank) {
            admin.agree(request).await;
        } else {
            let answer = admin.ask(request.clone()).await.0;
            assert_eq!(answer, Ok(()), "{request:?}");
        }
    }
    world.server.shutdown().await;
}
