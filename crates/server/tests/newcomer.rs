//! A new server, made from the file that is given with it, as whoever arrives
//! there without any role finds it, action by action (F597, X210); then with the
//! role « Membre ». Against a real server.

mod common;
mod files_common;
mod members_common;
mod mirror_common;
mod raw_common;
mod support;

use common::Client;
use common::roles::{MEMBER, VISITOR, grant, role_id};
use disvoice_protocol::{
    ChannelAction, ChannelId, ChannelType, ClientMessage, ConfigRequest, DirectRequest, Emoji,
    ErrorCode, HistoryAnchor, MessageBody, MessageId, OutgoingContent, SelfVoice, ServerMessage,
    UserId,
};
use disvoice_server::{RunningServer, ServerOptions, start};
use files_common::{Session, file};
use members_common::ask_offline;
use mirror_common::{Paths, names};

/// The file of the server, whose admin is `admin`, on free ports.
fn provided(admin: &Client) -> String {
    let key = admin.identity.public_key().to_hex();
    let mut text = include_str!("../config/disvoice.toml").to_owned();
    for (from, to) in [
        ("\nadmins = []", format!("\nadmins = [\"{key}\"]")),
        (
            "\nbind_address = \"0.0.0.0\"",
            "\nbind_address = \"127.0.0.1\"".to_owned(),
        ),
        ("\nwebsocket_port = 7443", "\nwebsocket_port = 0".to_owned()),
        ("\naudio_port = 7444", "\naudio_port = 0".to_owned()),
    ] {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text = text.replace(from, &to);
    }
    text
}

/// Started as it is, without what the other tests give to everybody.
async fn new_server(paths: &Paths, admin: &Client) -> RunningServer {
    paths.write(&provided(admin));
    let options = ServerOptions::mirrored(paths.file.clone(), paths.data.clone());
    start(options).await.unwrap()
}

/// What is there when the newcomer arrives.
struct Places {
    welcome: ChannelId,
    talk: ChannelId,
    voice: ChannelId,
    admin: UserId,
    /// Of the admin, in the welcome channel.
    message: MessageId,
    member: UserId,
}

fn text(channel_id: ChannelId, text: &str) -> ClientMessage {
    let content = OutgoingContent::text(MessageBody::new(text).unwrap());
    ClientMessage::SendMessage {
        channel_id,
        content,
        reply_to: None,
    }
}

/// What someone without any right tries, and what it is answered.
async fn tried(
    session: &mut Session,
    places: &Places,
) -> Vec<(&'static str, Result<(), ErrorCode>)> {
    let emoji = Emoji::new("👍").unwrap();
    let message_id = places.message;
    let name = disvoice_protocol::ChannelName::new("à moi").unwrap();
    let history = |channel_id| ClientMessage::FetchHistory {
        channel_id,
        anchor: HistoryAnchor::Latest,
    };
    let mut answers = Vec::new();
    for (action, request) in [
        ("write", text(places.welcome, "bonjour")),
        ("read", history(places.welcome)),
        ("react", ClientMessage::AddReaction { message_id, emoji }),
        ("write elsewhere", text(places.talk, "bonjour")),
        ("read elsewhere", history(places.talk)),
        (
            "join a voice",
            ClientMessage::JoinVoice {
                channel_id: places.voice,
                self_voice: SelfVoice::Open,
            },
        ),
        (
            "delete the message of another",
            ClientMessage::DeleteMessage { message_id },
        ),
        (
            "write in private",
            ClientMessage::Direct(DirectRequest::OpenDirect {
                user_id: places.member,
            }),
        ),
        (
            "kick",
            ClientMessage::Kick {
                user_id: places.admin,
            },
        ),
        (
            "create a channel",
            ClientMessage::CreateChannel {
                category_id: None,
                name,
                channel_type: ChannelType::Text,
            },
        ),
        ("take a role", grant(session.user_id, MEMBER)),
        (
            "read the file",
            ClientMessage::Config(ConfigRequest::GetConfig),
        ),
        (
            "list the members of the administration",
            ask_offline(None, None),
        ),
    ] {
        answers.push((action, session.ask(request).await.0));
    }
    let upload = session.begin(places.welcome, file("a.txt", 1)).await;
    answers.push(("send a file", upload.map(|_| ())));
    answers
}

/// F597, X210: they are a visitor, who only sees « accueil », where they read
/// and write; the other channels do not exist for them, nor do the members.
#[tokio::test]
async fn a_newcomer_reads_and_writes_in_the_welcome_channel_and_nothing_else() {
    let (paths, admin) = (Paths::new(), Client::new());
    let server = new_server(&paths, &admin).await;
    let address = server.local_addr();
    let mut chief = Session::open(address, &admin, "chef").await;
    let mut member = Session::open(address, &Client::new(), "lou").await;
    chief.ask(grant(member.user_id, MEMBER)).await.0.unwrap();
    let mut newcomer = Session::open(address, &Client::new(), "nouvelle").await;
    // Since their arrival: they read nothing of what precedes.
    let welcome = chief.channel("accueil");
    let message = chief.send(welcome, Some("bienvenue"), &[]).await;
    let places = Places {
        message: message.unwrap().id,
        welcome,
        talk: chief.channel("discussion"),
        voice: chief.channel("Salon vocal"),
        admin: chief.user_id,
        member: member.user_id,
    };

    let seen = &newcomer.server;
    assert_eq!(names(&seen.channels), ["accueil"]);
    let may = |action: &ChannelAction| seen.channels[0].can.contains(*action);
    let can: Vec<_> = ChannelAction::ALL.into_iter().filter(may).collect();
    assert_eq!(can, [ChannelAction::View, ChannelAction::Write]);
    assert!(seen.categories.is_empty(), "nor the name of a category");
    assert_eq!(seen.member_count, None);
    let known = |user| seen.users.iter().any(|online| online.user_id == user);
    assert!(!known(places.member), "nobody tells that lou is there");
    let own = seen
        .users
        .iter()
        .find(|user| user.user_id == newcomer.user_id);
    assert_eq!(own.unwrap().standing.roles.as_slice(), [role_id(VISITOR)]);

    for (action, answer) in tried(&mut newcomer, &places).await {
        let expected = match action {
            "write" | "read" => Ok(()),
            // What they do not see does not exist.
            "write elsewhere" | "read elsewhere" | "join a voice" => Err(ErrorCode::NotFound),
            "send a file" => Err(ErrorCode::FilesNotAllowed),
            _ => Err(ErrorCode::Forbidden),
        };
        assert_eq!(answer, expected, "{action}");
    }

    // Given the role of the members, all that the file gives to it.
    chief.ask(grant(newcomer.user_id, MEMBER)).await.0.unwrap();
    let refreshed =
        |message: &ServerMessage| matches!(message, ServerMessage::ViewRefreshed { .. });
    let ServerMessage::ViewRefreshed { server: seen } = newcomer.wait_for(refreshed).await else {
        unreachable!()
    };
    assert_eq!(seen.channels.len(), 4);
    assert!(seen.users.iter().any(|user| user.user_id == member.user_id));
    for (action, answer) in tried(&mut newcomer, &places).await {
        let expected = match action {
            "delete the message of another"
            | "kick"
            | "create a channel"
            | "take a role"
            | "read the file"
            | "list the members of the administration" => Err(ErrorCode::Forbidden),
            _ => Ok(()),
        };
        assert_eq!(answer, expected, "{action}");
    }
    member.ask(text(places.talk, "salut")).await.0.unwrap();
    server.shutdown().await;
}
