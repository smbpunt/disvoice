//! Picture of the server against a real server (T128, F361, F362, F365):
//! set by an admin through the transport of the profile pictures, heard by
//! every session, given in `welcome`, served by `GET /avatars/` with a
//! token only, held to 256 KiB and to the first bytes of a PNG, a JPEG or
//! a WebP, refused to a member, erased from the disk when replaced or
//! removed, kept across a restart.

mod avatar_common;
mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod server_photo_common;

use avatar_common::{GENERAL, MAX, download, jpeg, png, webp};
use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{AvatarSize, ErrorCode, MAX_AVATAR_BYTES};
use files_common::{Session, stored_files};
use server_photo_common::{begin, give, next_change, remove, send, set};

/// F361, F363, F365: the picture set by an admin reaches every session,
/// a newcomer finds it in `welcome`, and it is served byte for byte with a
/// token, never without.
#[tokio::test]
async fn an_admin_sets_the_picture_and_everyone_gets_it() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    assert_eq!(root.server.photo, None);
    let bytes = png(5000, 7);
    let photo = give(&mut root, address, &bytes).await;
    assert_eq!(next_change(&mut bob, &[]).await, Some(photo.clone()));
    let carol = Session::open(address, &Client::new(), "carol").await;
    assert_eq!(carol.server.photo, Some(photo.clone()));
    let served = download(address, Some(&carol.token), &photo).await;
    assert_eq!(served.status, 200);
    assert_eq!(served.body, bytes);
    assert_eq!(download(address, None, &photo).await.status, 401);
    assert_eq!(stored_files(data.path()), 1);
    server.shutdown().await;
}

/// F361, F362: a member can neither reserve, set nor remove the picture
/// (`forbidden`), even with an upload of an admin; nothing changes.
#[tokio::test]
async fn a_member_is_forbidden() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let photo = give(&mut root, address, &png(100, 1)).await;
    assert_eq!(begin(&mut alice, 100).await, Err(ErrorCode::Forbidden));
    let upload = send(&mut root, address, &png(100, 2)).await;
    assert_eq!(set(&mut alice, upload).await.0, Err(ErrorCode::Forbidden));
    assert_eq!(remove(&mut alice).await.0, Err(ErrorCode::Forbidden));
    let dave = Session::open(address, &Client::new(), "dave").await;
    assert_eq!(dave.server.photo, Some(photo));
    server.shutdown().await;
}

/// F361: 256 KiB accepted, one byte more refused before anything is sent.
#[tokio::test]
async fn the_picture_is_held_to_256_kib() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let max_bytes = AvatarSize::new(MAX_AVATAR_BYTES).unwrap();
    assert_eq!(
        begin(&mut root, MAX + 1).await,
        Err(ErrorCode::AvatarTooLarge { max_bytes })
    );
    let photo = give(&mut root, address, &webp(MAX, 3)).await;
    let served = download(address, Some(&root.token), &photo).await;
    assert_eq!((served.status, served.body.len()), (200, MAX));
    server.shutdown().await;
}

/// F361: a GIF and a file of any other kind are `not_an_image` by their
/// first bytes; the upload is erased with its content, the picture stays.
#[tokio::test]
async fn a_gif_or_another_file_is_not_an_image() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let photo = give(&mut root, address, &jpeg(300, 1)).await;
    let gif = b"GIF89a\x01\0\x01\0\0\0\0".to_vec();
    let text = b"Bonjour, ceci n'est pas une image.".to_vec();
    for bytes in [gif, text] {
        let upload = send(&mut root, address, &bytes).await;
        assert_eq!(stored_files(data.path()), 2);
        assert_eq!(set(&mut root, upload).await.0, Err(ErrorCode::NotAnImage));
        assert_eq!(stored_files(data.path()), 1, "{bytes:?} erased");
        assert_eq!(
            set(&mut root, upload).await.0,
            Err(ErrorCode::UnknownUpload)
        );
    }
    let eve = Session::open(address, &Client::new(), "eve").await;
    assert_eq!(eve.server.photo, Some(photo));
    server.shutdown().await;
}

/// F362, F365: a new picture erases the old one from the disk (its
/// identifier answers `404`); the removal erases the last one, tells
/// everyone, and a second removal finds nothing.
#[tokio::test]
async fn replacing_and_removing_erase_the_old_picture() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let old = give(&mut root, address, &png(100, 1)).await;
    let new = give(&mut root, address, &png(100, 2)).await;
    assert_ne!(old, new);
    assert_eq!(stored_files(data.path()), 1);
    assert_eq!(download(address, Some(&bob.token), &old).await.status, 404);
    assert_eq!(next_change(&mut bob, &[]).await, Some(old));
    assert_eq!(next_change(&mut bob, &[]).await, Some(new.clone()));
    let (answer, before) = remove(&mut root).await;
    assert_eq!(answer, Ok(()));
    assert_eq!(next_change(&mut root, &before).await, None);
    assert_eq!(next_change(&mut bob, &[]).await, None);
    assert_eq!(stored_files(data.path()), 0);
    assert_eq!(download(address, Some(&bob.token), &new).await.status, 404);
    assert_eq!(remove(&mut root).await.0, Err(ErrorCode::NotFound));
    let carol = Session::open(address, &Client::new(), "carol").await;
    assert_eq!(carol.server.photo, None);
    server.shutdown().await;
}

/// F365: after a restart, the picture is in `welcome` under the same
/// identifier and served.
#[tokio::test]
async fn a_restart_keeps_the_picture() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let config = || config_with_admin(&admin, GENERAL);
    let server = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let bytes = png(700, 4);
    let photo = give(&mut root, address, &bytes).await;
    server.shutdown().await;
    drop(root);

    let server = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let bob = Session::open(address, &Client::new(), "bob").await;
    assert_eq!(bob.server.photo, Some(photo.clone()));
    let served = download(address, Some(&bob.token), &photo).await;
    assert_eq!((served.status, served.body), (200, bytes));
    assert_eq!(stored_files(data.path()), 1);
    server.shutdown().await;
}
