//! Picture of the server against a real server, at its edges (T128, F361,
//! F362, F365, F366): its content shared with a file and a profile picture,
//! the same bytes set twice, its upload offered to the other targets and to
//! another session, a banned token, direct messages disabled, and its
//! disabled state across a restart.

mod avatar_common;
mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod gifs_common;
mod raw_common;
mod server_photo_common;

use std::time::Duration;

use avatar_common::{GENERAL, download, png};
use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{BanDuration, ClientMessage, ErrorCode, FeatureState};
use files_common::{Session, get, stored_files};
use server_photo_common::{give, remove, send, set, switch};

/// F365: a file and a profile picture share the content of the picture of
/// the server; removing then replacing the picture leaves that content on
/// the disk, the file downloadable and the profile picture served.
#[tokio::test]
async fn a_shared_content_outlives_the_picture() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let shared = png(500, 9);
    let upload = alice.upload(address, general, "a.png", &shared).await;
    let message = alice.send(general, None, &[upload]).await.unwrap();
    let file = format!("/files/{}", message.content.attachments()[0].id);
    let avatar = avatar_common::give(&mut alice, address, &shared).await;
    give(&mut root, address, &shared).await;
    assert_eq!(stored_files(data.path()), 1);

    assert_eq!(remove(&mut root).await.0, Ok(()));
    still_there(address, &alice, (&file, &avatar), &shared).await;
    give(&mut root, address, &shared).await;
    give(&mut root, address, &png(500, 10)).await;
    still_there(address, &alice, (&file, &avatar), &shared).await;
    assert_eq!(stored_files(data.path()), 2);
    server.shutdown().await;
}

/// The file and the profile picture are served whole.
async fn still_there(
    address: std::net::SocketAddr,
    session: &Session,
    (file, avatar): (&str, &disvoice_protocol::AvatarId),
    bytes: &[u8],
) {
    let downloaded = get(address, Some(&session.token), file).await;
    assert_eq!(
        (downloaded.status, downloaded.body.as_slice()),
        (200, bytes)
    );
    let served = download(address, Some(&session.token), avatar).await;
    assert_eq!((served.status, served.body.as_slice()), (200, bytes));
}

/// F361, F365: the same bytes set twice give a new identifier; the old one
/// answers `404`; one content is stored.
#[tokio::test]
async fn the_same_bytes_set_again_get_a_new_identifier() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let bytes = png(300, 4);
    let first = give(&mut root, address, &bytes).await;
    let second = give(&mut root, address, &bytes).await;
    assert_ne!(first, second);
    assert_eq!(
        download(address, Some(&root.token), &first).await.status,
        404
    );
    let served = download(address, Some(&root.token), &second).await;
    assert_eq!((served.status, served.body), (200, bytes));
    assert_eq!(stored_files(data.path()), 1);
    server.shutdown().await;
}

/// F361: an upload for the picture of the server is no profile picture,
/// no attachment and no GIF; another admin does not know it, nor the next
/// session of the same admin. It still serves its own session afterwards.
#[tokio::test]
async fn the_upload_serves_only_its_target_and_its_session() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let other_admin = Client::new();
    let admins = format!(
        "admins = [\"{}\", \"{}\"]\n{GENERAL}",
        admin.identity.public_key().to_hex(),
        other_admin.identity.public_key().to_hex()
    );
    let config = common::config(&admins);
    let server = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut chief = Session::open(address, &other_admin, "chief").await;
    let general = root.channel("général");
    let upload = send(&mut root, address, &png(200, 3)).await;
    let unknown = Err(ErrorCode::UnknownUpload);

    assert_eq!(avatar_common::set(&mut root, upload).await.0, unknown);
    assert_eq!(
        root.send(general, None, &[upload]).await,
        Err(ErrorCode::UnknownUpload)
    );
    assert_eq!(
        gifs_common::import_upload(&mut root, upload, "x").await,
        unknown
    );
    assert_eq!(set(&mut chief, upload).await.0, unknown);
    assert_eq!(set(&mut root, upload).await.0, Ok(()));
    let pending = send(&mut root, address, &png(200, 4)).await;
    drop(root);
    let mut again = Session::open(address, &admin, "root").await;
    assert_eq!(set(&mut again, pending).await.0, unknown);
    server.shutdown().await;
}

/// F365: the token of a banned member no longer reads the picture.
#[tokio::test]
async fn a_banned_token_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let photo = give(&mut root, address, &png(100, 1)).await;
    assert_eq!(
        download(address, Some(&bob.token), &photo).await.status,
        200
    );
    let ban = ClientMessage::Ban {
        user_id: bob.user_id,
        duration: BanDuration::Permanent,
    };
    assert_eq!(root.ask(ban).await.0, Ok(()));
    let mut status = 0;
    for _ in 0..50 {
        status = download(address, Some(&bob.token), &photo).await.status;
        if status == 401 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(status, 401, "token of a banned member");
    server.shutdown().await;
}

/// F366, F367: direct messages disabled leave the picture of the server
/// changeable.
#[tokio::test]
async fn direct_messages_disabled_leave_the_picture() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let off = |toml: &str| {
        let start = toml.find("[direct_messages]").expect("section written");
        let (head, tail) = toml.split_at(start);
        format!(
            "{head}{}",
            tail.replacen("enabled = true", "enabled = false", 1)
        )
    };
    blocking_common::apply_edited(&mut root, off).await;
    let photo = give(&mut root, address, &png(100, 2)).await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    assert_eq!(bob.server.features.direct_messages, FeatureState::Disabled);
    assert_eq!(bob.server.photo, Some(photo));
    server.shutdown().await;
}

/// F366: `server_photo = false` is kept across a restart: the picture
/// stays hidden and unserved, then comes back once enabled.
#[tokio::test]
async fn a_disabled_picture_stays_disabled_after_a_restart() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let config = || config_with_admin(&admin, GENERAL);
    let server = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let photo = give(&mut root, address, &png(100, 3)).await;
    switch(&mut root, false).await;
    server.shutdown().await;
    drop(root);

    let server = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    assert_eq!(root.server.features.server_photo, FeatureState::Disabled);
    assert_eq!(root.server.photo, None);
    assert_eq!(
        download(address, Some(&root.token), &photo).await.status,
        404
    );
    switch(&mut root, true).await;
    let served = download(address, Some(&root.token), &photo).await;
    assert_eq!(served.status, 200);
    server.shutdown().await;
}
