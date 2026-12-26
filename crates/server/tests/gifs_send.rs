//! Sending a GIF of the library, against a real server (F250): an ordinary
//! file of a message without text, with the file right of the channel and
//! the member quota; a reply is allowed. A removed GIF stays in the
//! messages already sent.

mod common;
mod files_common;
mod gifs_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use disvoice_protocol::{ClientMessage, ErrorCode, FileKind, GifId, QuotaScope, Reply};
use files_common::{Session, get};
use gifs_common::{THUMBNAIL, gif_bytes, gif_named, import, remove, send_gif};
use storage_common::{quotas, set_limits, start_server};

const CHANNELS: &str = "\
[[channels]]\nname = \"général\"\ntype = \"text\"\n\
[[channels]]\nname = \"annonces\"\ntype = \"text\"\nfiles = \"admins\"\n\
[[channels]]\nname = \"fermé\"\ntype = \"text\"\nfiles = \"nobody\"\n\
[[channels]]\nname = \"secret\"\ntype = \"text\"\naudience = \"admins\"\n";

/// F250: the GIF arrives as the single file of a message without text,
/// named after the GIF, downloadable like any file; a reply quotes.
#[tokio::test]
async fn a_sent_gif_is_an_ordinary_file() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let bytes = gif_bytes("chat");
    assert_eq!(import(&mut admin, address, "chat", &bytes).await, Ok(()));
    let chat = gif_named(&mut alice, "chat").await;
    let question = alice.send(general, Some("quoi ?"), &[]).await.unwrap();
    let sent = send_gif(&mut alice, general, chat, Some(question.id))
        .await
        .unwrap();
    assert_eq!(sent.content.as_text().unwrap().body(), None);
    let quoted = matches!(
        sent.reply,
        Some(Reply::Available { message_id, .. }) if message_id == question.id
    );
    assert!(quoted, "a reply quotes");
    let [file] = sent.content.attachments() else {
        panic!("one file expected");
    };
    assert_eq!(file.name.as_str(), "chat.gif");
    assert_eq!(file.size.get(), bytes.len() as u64);
    assert!(matches!(file.kind, FileKind::Image { .. }));
    let path = format!("/files/{}", file.id);
    assert_eq!(get(address, Some(&alice.token), &path).await.body, bytes);
    let thumbnail = format!("{path}/thumbnail");
    let small = get(address, Some(&alice.token), &thumbnail).await;
    assert_eq!(small.body, THUMBNAIL);
    server.shutdown().await;
}

/// F236, F250: the file right of the channel applies; a reserved channel is
/// unknown to a member; an unknown or removed GIF is not found.
#[tokio::test]
async fn a_sent_gif_follows_the_file_right() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let [annonces, closed, secret] = ["annonces", "fermé", "secret"].map(|n| admin.channel(n));
    assert_eq!(
        import(&mut admin, address, "chat", &gif_bytes("a")).await,
        Ok(())
    );
    let chat = gif_named(&mut alice, "chat").await;
    let refused = |result: Result<_, ErrorCode>| result.map(|_| ()).unwrap_err();
    let member = send_gif(&mut alice, annonces, chat.clone(), None).await;
    assert_eq!(refused(member), ErrorCode::FilesNotAllowed);
    assert!(
        send_gif(&mut admin, annonces, chat.clone(), None)
            .await
            .is_ok()
    );
    let nobody = send_gif(&mut admin, closed, chat.clone(), None).await;
    assert_eq!(refused(nobody), ErrorCode::FilesNotAllowed);
    let hidden = send_gif(&mut alice, secret, chat.clone(), None).await;
    assert_eq!(refused(hidden), ErrorCode::NotFound);
    let general = alice.channel("général");
    let unknown = send_gif(&mut alice, general, GifId::new("inconnu").unwrap(), None).await;
    assert_eq!(refused(unknown), ErrorCode::NotFound);
    assert_eq!(remove(&mut admin, chat.clone()).await, Ok(()));
    let removed = send_gif(&mut alice, general, chat, None).await;
    assert_eq!(refused(removed), ErrorCode::NotFound);
    server.shutdown().await;
}

/// F250, F259: a sent GIF counts for its sender's quota, just at and one
/// byte above.
#[tokio::test]
async fn a_sent_gif_counts_for_the_member_quota() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let bytes = gif_bytes("0123456789");
    let size = bytes.len() as u64;
    assert_eq!(import(&mut admin, address, "chat", &bytes).await, Ok(()));
    let chat = gif_named(&mut alice, "chat").await;
    let refused = |result: Result<_, ErrorCode>| result.map(|_| ()).unwrap_err();
    set_limits(&mut admin, quotas(None, Some(size - 1)))
        .await
        .unwrap();
    let above = send_gif(&mut alice, general, chat.clone(), None).await;
    let member = ErrorCode::StorageQuotaReached {
        scope: QuotaScope::Member,
    };
    assert_eq!(refused(above), member);
    set_limits(&mut admin, quotas(None, Some(size)))
        .await
        .unwrap();
    assert!(
        send_gif(&mut alice, general, chat.clone(), None)
            .await
            .is_ok()
    );
    let again = send_gif(&mut alice, general, chat.clone(), None).await;
    assert_eq!(refused(again), member);
    server.shutdown().await;
}

/// F250, F259: a sent GIF adds nothing to the disk: the total quota
/// refuses it only once the disk is already beyond it.
#[tokio::test]
async fn a_sent_gif_is_refused_by_a_total_quota_already_passed() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let bytes = gif_bytes("0123456789");
    assert_eq!(import(&mut admin, address, "chat", &bytes).await, Ok(()));
    let chat = gif_named(&mut alice, "chat").await;
    // The library holds the GIF and its thumbnail, nothing more.
    let held = (bytes.len() + THUMBNAIL.len()) as u64;
    set_limits(&mut admin, quotas(Some(held), None))
        .await
        .unwrap();
    let sent = send_gif(&mut alice, general, chat.clone(), None).await;
    assert!(sent.is_ok(), "exactly full");
    set_limits(&mut admin, quotas(Some(held - 1), None))
        .await
        .unwrap();
    let beyond = send_gif(&mut alice, general, chat, None).await;
    let server_scope = ErrorCode::StorageQuotaReached {
        scope: QuotaScope::Server,
    };
    assert_eq!(beyond.map(|_| ()), Err(server_scope));
    server.shutdown().await;
}

/// F251: a removed GIF leaves the library, not the messages that carry it:
/// they still download it; its content leaves the disk with the last one.
#[tokio::test]
async fn a_removed_gif_stays_in_its_messages() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let bytes = gif_bytes("chat");
    assert_eq!(import(&mut admin, address, "chat", &bytes).await, Ok(()));
    let chat = gif_named(&mut alice, "chat").await;
    let sent = send_gif(&mut alice, general, chat.clone(), None)
        .await
        .unwrap();
    assert_eq!(files_common::stored_files(data.path()), 2);
    assert_eq!(remove(&mut admin, chat.clone()).await, Ok(()));
    let file = sent.content.attachments()[0].id;
    let path = format!("/files/{file}");
    assert_eq!(get(address, Some(&alice.token), &path).await.body, bytes);
    let gif_path = format!("/gifs/{}", chat.as_str());
    assert_eq!(
        get(address, Some(&alice.token), &gif_path).await.status,
        404
    );
    assert_eq!(files_common::stored_files(data.path()), 2);
    let delete = ClientMessage::DeleteMessage {
        message_id: sent.id,
    };
    assert_eq!(alice.ask(delete).await.0, Ok(()));
    assert_eq!(files_common::stored_files(data.path()), 0);
    server.shutdown().await;
}
