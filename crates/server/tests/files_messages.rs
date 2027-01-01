//! Files of the messages against a real server (F30, F233, F236, F238):
//! up to 5 files, uploads that belong to their session and channel, the
//! file setting of the channels, files removed by an edit.

mod common;
mod files_common;
mod raw_common;

use common::roles::{MEMBER, grant};
use common::settings::{Whom, allow, set_in};
use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{ChannelAction, ClientMessage, ErrorCode, ServerMessage};
use files_common::{Session, file, get, put, stored_files};
use tokio_tungstenite::tungstenite::Message;

const CHANNELS: &str = "\
[[channels]]\nname = \"général\"\ntype = \"text\"\n\
[[channels]]\nname = \"annonces\"\ntype = \"text\"\nsend_files = []\n\
[[channels]]\nname = \"membres\"\ntype = \"text\"\nsend_files = [\"Membre\"]\n\
[[channels]]\nname = \"autre\"\ntype = \"text\"\n";

/// F234, F30: five files in one message, without text; a sixth makes the
/// frame invalid.
#[tokio::test]
async fn five_files_are_accepted_six_refused() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let mut uploads = Vec::new();
    for index in 0..6 {
        let name = format!("f{index}.txt");
        uploads.push(alice.upload(address, general, &name, name.as_bytes()).await);
    }
    let message = alice.send(general, None, &uploads[..5]).await.unwrap();
    let names: Vec<&str> = message
        .content
        .attachments()
        .iter()
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(names, ["f0.txt", "f1.txt", "f2.txt", "f3.txt", "f4.txt"]);
    let ids: Vec<String> = uploads.iter().map(|id| id.to_string()).collect();
    let frame = format!(
        r#"{{"request_id":90,"type":"send_message","channel_id":{general},"body":null,"attachments":[{}]}}"#,
        ids.join(",")
    );
    alice.raw.send_raw(Message::text(frame)).await;
    let refused = alice
        .wait_for(|m| matches!(m, ServerMessage::Error { .. }))
        .await;
    let ServerMessage::Error { error, .. } = refused else {
        unreachable!()
    };
    assert_eq!(error, ErrorCode::MalformedMessage);
    // The sent uploads are spent; the sixth is still there.
    assert_eq!(
        alice.send(general, None, &uploads[..1]).await,
        Err(ErrorCode::UnknownUpload)
    );
    assert!(
        alice
            .send(general, Some("seul"), &uploads[5..])
            .await
            .is_ok()
    );
    server.shutdown().await;
}

/// F233: an upload is attached only by its session, in its channel, once
/// complete; another session cannot send its bytes either.
#[tokio::test]
async fn an_upload_belongs_to_its_session_and_channel() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let alice_client = Client::new();
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let (general, other) = (alice.channel("général"), alice.channel("autre"));
    let upload = alice.begin(general, file("a.txt", 3)).await.unwrap();
    let path = format!("/uploads/{upload}");
    assert_eq!(
        put(address, Some(&bob.token), &path, b"abc").await.status,
        404
    );
    assert_eq!(
        alice.send(general, None, &[upload]).await,
        Err(ErrorCode::UploadIncomplete)
    );
    assert_eq!(
        put(address, Some(&alice.token), &path, b"abc").await.status,
        204
    );
    assert_eq!(
        bob.send(general, None, &[upload]).await,
        Err(ErrorCode::UnknownUpload)
    );
    assert_eq!(
        alice.send(other, None, &[upload]).await,
        Err(ErrorCode::UnknownUpload)
    );
    // A new session of the same person does not inherit the upload.
    let mut twin = Session::open(address, &alice_client.twin(), "alice").await;
    assert_eq!(
        twin.send(general, None, &[upload]).await,
        Err(ErrorCode::UnknownUpload)
    );
    server.shutdown().await;
}

/// F236, F604: whoever is not in the list does not send, and an admin always
/// does.
#[tokio::test]
async fn the_file_setting_of_a_channel_is_enforced() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = Session::open(address, &admin, "chef").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let (news, members) = (alice.channel("annonces"), alice.channel("membres"));
    assert_eq!(
        alice.begin(news, file("a", 1)).await,
        Err(ErrorCode::FilesNotAllowed)
    );
    assert!(chief.begin(news, file("a", 1)).await.is_ok());
    assert_eq!(
        alice.begin(members, file("a", 1)).await,
        Err(ErrorCode::FilesNotAllowed)
    );
    assert!(chief.begin(members, file("a", 1)).await.is_ok());
    let give = grant(alice.user_id, MEMBER);
    assert_eq!(chief.ask(give).await.0, Ok(()));
    assert!(alice.begin(members, file("a", 1)).await.is_ok());
    assert_eq!(
        alice.begin(news, file("a", 1)).await,
        Err(ErrorCode::FilesNotAllowed)
    );
    server.shutdown().await;
}

/// F236: the setting changes live, members are refused to change it, and
/// `send_message` reads it again.
#[tokio::test]
async fn the_file_setting_changes_live() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = Session::open(address, &admin, "chef").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let pending = alice.upload(address, general, "a.txt", b"a").await;
    let close = |whom| set_in(general, allow(ChannelAction::SendFiles, whom));
    assert_eq!(
        alice.ask(close(Whom::Admins)).await.0,
        Err(ErrorCode::Forbidden)
    );
    assert_eq!(chief.ask(close(Whom::Admins)).await.0, Ok(()));
    let changed = alice
        .wait_for(|m| matches!(m, ServerMessage::LayoutChanged { .. }))
        .await;
    let ServerMessage::LayoutChanged { channels, .. } = changed else {
        unreachable!()
    };
    let shown = channels
        .iter()
        .find(|channel| channel.id == general)
        .unwrap();
    assert!(!shown.can.contains(ChannelAction::SendFiles));
    assert_eq!(
        alice.send(general, None, &[pending]).await,
        Err(ErrorCode::FilesNotAllowed)
    );
    assert_eq!(
        alice.begin(general, file("b", 1)).await,
        Err(ErrorCode::FilesNotAllowed)
    );
    // Text still goes through.
    assert!(alice.send(general, Some("texte"), &[]).await.is_ok());
    assert_eq!(chief.ask(close(Whom::Everyone)).await.0, Ok(()));
    assert!(alice.send(general, None, &[pending]).await.is_ok());
    server.shutdown().await;
}

/// F238: the author removes a file, which leaves the disk; another cannot;
/// the last file of a message without text stays unless a text is written.
#[tokio::test]
async fn files_are_removed_by_editing() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut chief = Session::open(address, &admin, "chef").await;
    let general = alice.channel("général");
    let first = alice.upload(address, general, "un.txt", b"un").await;
    let second = alice.upload(address, general, "deux.txt", b"deux").await;
    let sent = alice.send(general, None, &[first, second]).await.unwrap();
    let files: Vec<_> = sent.content.attachments().iter().map(|f| f.id).collect();
    assert_eq!(stored_files(data.path()), 2);
    assert_eq!(
        chief.edit(sent.id, None, &files[..1]).await,
        Err(ErrorCode::Forbidden)
    );
    let edited = alice.edit(sent.id, None, &files[..1]).await.unwrap();
    let left: Vec<_> = edited.content.attachments().iter().map(|f| f.id).collect();
    assert_eq!(left, &files[1..]);
    assert_eq!(stored_files(data.path()), 1, "erased before the answer");
    let gone = get(address, Some(&alice.token), &format!("/files/{}", files[0])).await;
    assert_eq!(gone.status, 404);
    assert_eq!(
        alice.edit(sent.id, None, &files[1..]).await,
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(
        alice.edit(sent.id, None, &files[..1]).await,
        Err(ErrorCode::NotFound)
    );
    let text_only = alice
        .edit(sent.id, Some("plus de fichier"), &files[1..])
        .await
        .unwrap();
    assert!(text_only.content.attachments().is_empty());
    assert_eq!(stored_files(data.path()), 0);
    assert_eq!(
        alice.edit(sent.id, None, &[]).await,
        Err(ErrorCode::InvalidState)
    );
    server.shutdown().await;
}

/// F33, F233: a deleted message takes its file off the disk; a content shared
/// by two messages stays for the other.
#[tokio::test]
async fn deleting_a_message_erases_its_files() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let one = alice.upload(address, general, "a.txt", b"pareil").await;
    let two = alice.upload(address, general, "b.txt", b"pareil").await;
    let three = alice.upload(address, general, "c.txt", b"unique").await;
    let first = alice.send(general, None, &[one]).await.unwrap();
    let second = alice.send(general, None, &[two]).await.unwrap();
    let third = alice.send(general, None, &[three]).await.unwrap();
    assert_eq!(stored_files(data.path()), 2, "same content stored once");
    let delete = |message_id| ClientMessage::DeleteMessage { message_id };
    assert_eq!(alice.ask(delete(third.id)).await.0, Ok(()));
    assert_eq!(stored_files(data.path()), 1);
    assert_eq!(alice.ask(delete(first.id)).await.0, Ok(()));
    assert_eq!(stored_files(data.path()), 1);
    let kept = second.content.attachments()[0].id;
    let response = get(address, Some(&alice.token), &format!("/files/{kept}")).await;
    assert_eq!(response.body, b"pareil");
    let removed = first.content.attachments()[0].id;
    assert_eq!(
        get(address, Some(&alice.token), &format!("/files/{removed}"))
            .await
            .status,
        404
    );
    assert_eq!(alice.ask(delete(second.id)).await.0, Ok(()));
    assert_eq!(stored_files(data.path()), 0);
    server.shutdown().await;
}

/// F83: deleting a channel erases the files of its messages.
#[tokio::test]
async fn deleting_a_channel_erases_its_files() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = Session::open(address, &admin, "chef").await;
    let other = chief.channel("autre");
    let upload = chief.upload(address, other, "a.txt", b"contenu").await;
    chief.send(other, None, &[upload]).await.unwrap();
    assert_eq!(stored_files(data.path()), 1);
    let delete = ClientMessage::DeleteChannel { channel_id: other };
    assert_eq!(chief.ask(delete).await.0, Ok(()));
    assert_eq!(stored_files(data.path()), 0);
    server.shutdown().await;
}
