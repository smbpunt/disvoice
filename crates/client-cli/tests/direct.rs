//! Conversations and the command line, against a real server (F330,
//! F371): `connect` and `chat listen` print nothing of a conversation the
//! identity takes part in, `channels list` neither shows nor counts one,
//! and `chat` refuses a conversation like an unknown channel. The witness:
//! a message of the channel, written after, is printed.

mod support;

use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelId, ClientMessage, ConversationName, DirectEvent, DirectRequest, GroupInvitees,
    MessageBody, OutgoingContent, ServerMessage, UserId,
};
use support::{Running, arguments, cli, member, online, run, server, wait_for};

/// What the conversations hold; none of it may be printed.
const SECRETS: [&str; 4] = [
    "texte-confidentiel",
    "groupe-confidentiel",
    "message-de-groupe",
    "conversation",
];

/// A request of protocol 9 that answers with a conversation: its place.
async fn conversation(connection: &mut Connection, request: DirectRequest) -> ChannelId {
    connection
        .send(ClientMessage::Direct(request))
        .await
        .unwrap();
    wait_for(connection, |message| match message {
        ServerMessage::Direct(DirectEvent::Conversation { conversation, .. }) => {
            Some(conversation.parts().channel_id)
        }
        _ => None,
    })
    .await
}

/// Posts `text` in `place` and waits for its echo.
async fn write(connection: &mut Connection, place: ChannelId, text: &str) {
    let message = ClientMessage::SendMessage {
        channel_id: place,
        content: OutgoingContent::text(MessageBody::new(text).unwrap()),
        reply_to: None,
    };
    connection.send(message).await.unwrap();
    wait_for(connection, |message| match message {
        ServerMessage::MessageCreated { message } => (message.channel_id == place).then_some(()),
        _ => None,
    })
    .await;
}

/// Plume writes to `clio` in a direct message and in a named group with
/// Zephyr, then « témoin » in the channel: the places of the direct
/// message and of the group.
async fn chatter(plume: &mut Connection, clio: UserId, zephyr: UserId) -> [ChannelId; 2] {
    let direct = conversation(plume, DirectRequest::OpenDirect { user_id: clio }).await;
    write(plume, direct, "texte-confidentiel").await;
    let group = DirectRequest::CreateGroup {
        user_ids: GroupInvitees::new(vec![clio, zephyr]).unwrap(),
        name: Some(ConversationName::new("groupe-confidentiel").unwrap()),
    };
    let group = conversation(plume, group).await;
    write(plume, group, "message-de-groupe").await;
    let channel = plume.welcome().server.channels[0].id;
    write(plume, channel, "témoin").await;
    [direct, group]
}

fn assert_hidden(output: &[String]) {
    for line in output {
        for secret in SECRETS {
            assert!(!line.contains(secret), "{secret} in {line}");
        }
    }
}

/// F371: `connect` prints the events of the server as JSON, none of a
/// conversation.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn connect_prints_nothing_of_a_conversation() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let dir = tempfile::tempdir().unwrap();
    let mut plume = member(&server, "plume").await;
    let zephyr = member(&server, "zephyr").await;
    let connect = Running::spawn(arguments(dir.path(), &server, "connect", &[]));
    let clio = online(&mut plume, "clio").await;
    chatter(&mut plume, clio, zephyr.welcome().user_id).await;
    let output = connect.lines_until("témoin").await;
    assert!(output.last().unwrap().contains("message_created"));
    assert_hidden(&output);
    server.shutdown().await;
}

/// F371: `chat listen` shows the channel, not the conversations; `channels
/// list` counts the unread of the channels only; `chat history` and `chat
/// send` refuse a conversation.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn chat_and_lists_show_no_conversation() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let dir = tempfile::tempdir().unwrap();
    let mut plume = member(&server, "plume").await;
    let zephyr = member(&server, "zephyr").await;
    let listen = Running::spawn(arguments(dir.path(), &server, "chat", &["listen"]));
    let clio = online(&mut plume, "clio").await;
    let places = chatter(&mut plume, clio, zephyr.welcome().user_id).await;
    let output = listen.lines_until("témoin").await;
    let chat = output
        .iter()
        .filter(|line| !line.starts_with("Nouvelle identité"));
    assert_eq!(chat.count(), 1, "the channel message only: {output:?}");
    assert_hidden(&output);
    drop(listen);

    let listed = cli(dir.path(), &server, "channels", &["list"]).await;
    assert!(
        listed.contains("Serveur « Test » — 1 non-lu(s) —"),
        "{listed}"
    );
    assert_hidden(&[listed]);
    for place in places {
        let place = place.to_string();
        for rest in [vec!["history", &place], vec!["send", &place, "bonjour"]] {
            let output = run(dir.path(), &server, "chat", &rest).await;
            let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            assert!(!output.status.success(), "{rest:?}: {stdout}");
            assert!(stderr.contains("unknown channel"), "{stderr}");
            assert_hidden(&[stdout, stderr]);
        }
    }
    server.shutdown().await;
}
