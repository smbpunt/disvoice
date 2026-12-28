//! Who reads a file, against a real server (F232, F245): the right to read
//! its message, read again at each request; a refused file answers exactly
//! like an unknown one. The search finds the files by their name.

mod common;
mod files_common;
mod raw_common;
mod voice_common;

use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, FileId, History, HistoryAnchor, SearchQuery,
    SearchScope, ServerMessage,
};
use files_common::{Response, Session, get, image, put};

const CHANNELS: &str = "\
[[channels]]\nname = \"général\"\ntype = \"text\"\nhistory = \"full\"\n\
[[channels]]\nname = \"secret\"\ntype = \"text\"\naudience = \"admins\"\nhistory = \"full\"\n\
[[channels]]\nname = \"récent\"\ntype = \"text\"\nhistory = \"since_join\"\n\
[[channels]]\nname = \"hall\"\ntype = \"voice\"\n\
[[channels]]\nname = \"coulisses\"\ntype = \"voice\"\naudience = \"admins\"\n";

/// Posts one image with its thumbnail in `channel` and returns its file.
async fn post_file(
    session: &mut Session,
    server: std::net::SocketAddr,
    channel: ChannelId,
    name: &str,
) -> FileId {
    let upload = session.begin(channel, image(name, 6, 3)).await.unwrap();
    for (part, bytes) in [("", b"pixels".as_slice()), ("/thumbnail", b"min")] {
        let path = format!("/uploads/{upload}{part}");
        assert_eq!(
            put(server, Some(&session.token), &path, bytes).await.status,
            204
        );
    }
    let message = session.send(channel, None, &[upload]).await.unwrap();
    message.content.attachments()[0].id
}

async fn download(session: &Session, server: std::net::SocketAddr, id: FileId) -> Response {
    get(server, Some(&session.token), &format!("/files/{id}")).await
}

/// The file and its thumbnail are both refused exactly like an unknown
/// file (F232).
async fn refused(session: &Session, server: std::net::SocketAddr, id: FileId, unknown: &Response) {
    same_as_unknown(&download(session, server, id).await, unknown);
    let thumbnail = format!("/files/{id}/thumbnail");
    same_as_unknown(
        &get(server, Some(&session.token), &thumbnail).await,
        unknown,
    );
}

/// A refused file is a `404` with the same head as an unknown file.
fn same_as_unknown(refused: &Response, unknown: &Response) {
    assert_eq!(refused.status, 404);
    assert_eq!(
        refused.head.replace(|c: char| c.is_ascii_digit(), ""),
        unknown.head.replace(|c: char| c.is_ascii_digit(), "")
    );
    assert!(refused.body.is_empty());
}

/// F74, F232: the file of a reserved channel is unknown to a member; the
/// admin downloads it. A member arrived later does not read a "since
/// arrival" file under their floor.
#[tokio::test]
async fn a_file_is_read_like_its_message() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = Session::open(address, &admin, "chef").await;
    let (general, secret, recent) = (
        chief.channel("général"),
        chief.channel("secret"),
        chief.channel("récent"),
    );
    let public = post_file(&mut chief, address, general, "public.txt").await;
    let hidden = post_file(&mut chief, address, secret, "caché.txt").await;
    let old = post_file(&mut chief, address, recent, "ancien.txt").await;
    let alice = Session::open(address, &Client::new(), "alice").await;
    let unknown = get(address, Some(&alice.token), "/files/999").await;
    assert_eq!(download(&alice, address, public).await.status, 200);
    let thumbnail = format!("/files/{public}/thumbnail");
    let shown = get(address, Some(&alice.token), &thumbnail).await;
    assert_eq!(
        (shown.status, shown.body.as_slice()),
        (200, b"min".as_slice())
    );
    refused(&alice, address, hidden, &unknown).await;
    refused(&alice, address, old, &unknown).await;
    assert_eq!(download(&chief, address, hidden).await.status, 200);
    let fresh = post_file(&mut chief, address, recent, "neuf.txt").await;
    assert_eq!(download(&alice, address, fresh).await.status, 200);
    // Read again at each request: once reserved, the file is gone for her.
    let reserve = ClientMessage::SetChannelAudience {
        channel_id: general,
        audience: disvoice_protocol::ChannelAudience::Admins,
    };
    assert_eq!(chief.ask(reserve).await.0, Ok(()));
    refused(&alice, address, public, &unknown).await;
    server.shutdown().await;
}

/// F110, F232: the guest of the voice of a reserved channel does not read
/// the files of its chat.
#[tokio::test]
async fn a_guest_does_not_read_the_reserved_files() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = Session::open(address, &admin, "chef").await;
    let (hall, backstage) = (chief.channel("hall"), chief.channel("coulisses"));
    let hidden = post_file(&mut chief, address, backstage, "plan.txt").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    assert_eq!(alice.ask(voice_common::join(hall)).await.0, Ok(()));
    let order = ClientMessage::MoveVoice {
        user_id: alice.user_id,
        channel_id: backstage,
    };
    assert_eq!(chief.ask(order).await.0, Ok(()));
    alice
        .wait_for(|m| matches!(m, ServerMessage::ViewRefreshed { .. }))
        .await;
    let unknown = get(address, Some(&alice.token), "/files/999").await;
    refused(&alice, address, hidden, &unknown).await;
    server.shutdown().await;
}

async fn search(session: &mut Session, text: &str) -> Vec<ChatMessage> {
    let request = ClientMessage::SearchMessages {
        scope: SearchScope::Server,
        query: SearchQuery::new(text).unwrap(),
        before: None,
    };
    let (result, mut early) = session.ask(request).await;
    assert_eq!(result, Ok(()));
    let page = match early.pop() {
        Some(page @ ServerMessage::SearchResults { .. }) => page,
        _ => {
            session
                .wait_for(|m| matches!(m, ServerMessage::SearchResults { .. }))
                .await
        }
    };
    let ServerMessage::SearchResults { messages, .. } = page else {
        unreachable!()
    };
    messages
}

/// F245: the search finds a message by the name of its files, rights
/// included; a removed file is no longer found.
#[tokio::test]
async fn files_are_found_by_name() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = Session::open(address, &admin, "chef").await;
    let (general, secret) = (chief.channel("général"), chief.channel("secret"));
    let upload = chief
        .upload(address, general, "Rapport-Été.pdf", b"x")
        .await;
    let other = chief.upload(address, general, "annexe.txt", b"y").await;
    let sent = chief
        .send(general, Some("voici"), &[upload, other])
        .await
        .unwrap();
    let hidden = chief
        .upload(address, secret, "rapport-secret.pdf", b"z")
        .await;
    chief.send(secret, None, &[hidden]).await.unwrap();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let found = search(&mut alice, "rapport ete").await;
    assert_eq!(found.iter().map(|m| m.id).collect::<Vec<_>>(), [sent.id]);
    assert_eq!(found[0].content.attachments().len(), 2, "search_results");
    assert_eq!(search(&mut chief, "rapport").await.len(), 2);
    let removed = sent.content.attachments()[0].id;
    chief
        .edit(sent.id, Some("voici"), &[removed])
        .await
        .unwrap();
    assert!(search(&mut alice, "rapport").await.is_empty());
    assert_eq!(search(&mut alice, "annexe").await.len(), 1);
    server.shutdown().await;
}

/// A page of the history of `channel` around `anchor`.
async fn page(
    session: &mut Session,
    channel: ChannelId,
    anchor: HistoryAnchor,
) -> Vec<ChatMessage> {
    let fetch = ClientMessage::FetchHistory {
        channel_id: channel,
        anchor,
    };
    assert_eq!(session.ask(fetch).await.0, Ok(()));
    let page = session
        .wait_for(|m| matches!(m, ServerMessage::History(_)))
        .await;
    let ServerMessage::History(History { messages, .. }) = page else {
        unreachable!()
    };
    messages
}

/// `docs/PROTOCOL.md`: `history` (latest and `around` pages) and the quote of a reply carry the files of
/// the messages; the quote gives the name of the first file.
#[tokio::test]
async fn history_carries_the_files() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = Session::open(address, &admin, "chef").await;
    let general = chief.channel("général");
    let upload = chief.upload(address, general, "carte.png", b"carte").await;
    let sent = chief.send(general, None, &[upload]).await.unwrap();
    let reply = ClientMessage::SendMessage {
        channel_id: general,
        content: disvoice_protocol::OutgoingContent::text(
            disvoice_protocol::MessageBody::new("merci").unwrap(),
        ),
        reply_to: Some(sent.id),
    };
    assert_eq!(chief.ask(reply).await.0, Ok(()));
    let around = HistoryAnchor::Around {
        message_id: sent.id,
    };
    for anchor in [HistoryAnchor::Latest, around] {
        let messages = page(&mut chief, general, anchor).await;
        let shown = messages.iter().find(|m| m.id == sent.id).unwrap();
        let files = shown.content.attachments();
        assert_eq!(files[0].name.as_str(), "carte.png", "{anchor:?}");
    }
    let messages = page(&mut chief, general, HistoryAnchor::Latest).await;
    let Some(disvoice_protocol::Reply::Available { content, .. }) = &messages[0].reply else {
        panic!("quote expected: {:?}", messages[0].reply);
    };
    assert_eq!(content.as_text().unwrap().body(), None);
    assert_eq!(
        content
            .as_text()
            .unwrap()
            .attachment()
            .map(|name| name.as_str()),
        Some("carte.png")
    );
    server.shutdown().await;
}

/// `docs/PROTOCOL.md`: `pins` carries the files of the messages.
#[tokio::test]
async fn pins_carry_the_files() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = Session::open(address, &admin, "chef").await;
    let general = chief.channel("général");
    let upload = chief.upload(address, general, "carte.png", b"carte").await;
    let sent = chief.send(general, None, &[upload]).await.unwrap();
    let pin = ClientMessage::PinMessage {
        message_id: sent.id,
    };
    assert_eq!(chief.ask(pin).await.0, Ok(()));
    let pins = ClientMessage::FetchPins {
        channel_id: general,
        before: None,
    };
    assert_eq!(chief.ask(pins).await.0, Ok(()));
    let page = chief
        .wait_for(|m| matches!(m, ServerMessage::Pins { .. }))
        .await;
    let ServerMessage::Pins { messages, .. } = page else {
        unreachable!()
    };
    let files = messages[0].content.attachments();
    assert_eq!(files[0].name.as_str(), "carte.png");
    server.shutdown().await;
}
