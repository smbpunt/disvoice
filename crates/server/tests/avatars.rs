//! Profile pictures against a real server (T108, F297, F298, F300, F303):
//! sent through the file transport, recognized by their twelve first bytes,
//! held to 256 KiB, served with the token of any live session, shown in
//! the lists, the messages and the profiles, erased from the disk when
//! replaced or never attached.

mod avatar_common;
mod common;
mod files_common;
mod profile_common;
mod raw_common;

use std::sync::Arc;

use avatar_common::{
    GENERAL, MAX, begin, download, give, jpeg, next_change, png, put_in_two, send, set, webp,
};
use common::{Client, config, start_server, start_server_with_clock};
use disvoice_protocol::{
    AvatarSize, ErrorCode, MAX_AVATAR_BYTES, Timestamp, UPLOAD_TTL_SECS, UploadId,
};
use disvoice_server::ManualClock;
use files_common::{Session, file, get, put, stored_files};
use profile_common::fetch_profile;

/// F298, F303: a picture sent, attached, then downloaded by another
/// session comes back byte for byte; everyone hears of it.
#[tokio::test]
async fn a_picture_is_sent_attached_and_downloaded() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let bytes = png(5000, 7);
    let avatar = give(&mut alice, address, &bytes).await;
    assert_eq!(
        next_change(&mut bob, &[], alice.user_id).await,
        Some(avatar.clone())
    );
    let served = download(address, Some(&bob.token), &avatar).await;
    assert_eq!(served.status, 200);
    assert_eq!(served.body, bytes);
    assert_eq!(served.header("content-length"), Some("5000"));
    assert_eq!(stored_files(data.path()), 1);
    server.shutdown().await;
}

/// F300: the picture is in the list of a newcomer, in the messages of its
/// author and in their profile, the session of the author included.
#[tokio::test]
async fn the_picture_shows_in_lists_messages_and_profiles() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let avatar = give(&mut alice, address, &jpeg(300, 1)).await;
    let general = alice.channel("général");
    let message = alice.send(general, Some("coucou"), &[]).await.unwrap();
    assert_eq!(message.author_avatar, Some(avatar.clone()));
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let listed = bob.server.users.iter().find(|u| u.user_id == alice.user_id);
    assert_eq!(listed.and_then(|u| u.avatar.clone()), Some(avatar.clone()));
    let profile = fetch_profile(&mut bob, alice.user_id).await.unwrap();
    assert_eq!(profile.avatar, Some(avatar.clone()));
    let me = bob.server.users.iter().find(|u| u.user_id == bob.user_id);
    assert_eq!(me.and_then(|u| u.avatar.clone()), None);
    server.shutdown().await;
}

/// F297: PNG, JPEG and WebP are accepted, whatever was announced.
#[tokio::test]
async fn png_jpeg_and_webp_are_accepted() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    for bytes in [png(12, 1), jpeg(40, 2), webp(12, 3)] {
        let avatar = give(&mut alice, address, &bytes).await;
        let served = download(address, Some(&alice.token), &avatar).await;
        assert_eq!(served.body, bytes);
    }
    assert_eq!(stored_files(data.path()), 1, "only the last one stays");
    server.shutdown().await;
}

/// F297, F298: a GIF, a PDF and a file of 11 bytes (one short of a WebP
/// signature) are `not_an_image`; the upload is erased with its content.
#[tokio::test]
async fn gif_pdf_and_short_files_are_not_images() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let gif = b"GIF89a\x01\0\x01\0\0\0\0".to_vec();
    let pdf = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3".to_vec();
    let short = webp(12, 0)[..11].to_vec();
    for bytes in [gif, pdf, short] {
        let upload = send(&mut alice, address, &bytes).await;
        assert_eq!(stored_files(data.path()), 1);
        assert_eq!(set(&mut alice, upload).await.0, Err(ErrorCode::NotAnImage));
        assert_eq!(stored_files(data.path()), 0, "{bytes:?} erased");
        assert_eq!(
            set(&mut alice, upload).await.0,
            Err(ErrorCode::UnknownUpload)
        );
    }
    let user = alice.user_id;
    let profile = fetch_profile(&mut alice, user).await.unwrap();
    assert_eq!(profile.avatar, None);
    server.shutdown().await;
}

/// F298: 256 KiB accepted, one byte more refused before anything is sent.
#[tokio::test]
async fn a_picture_is_held_to_256_kib() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let max_bytes = AvatarSize::new(MAX_AVATAR_BYTES).unwrap();
    assert_eq!(
        begin(&mut alice, MAX + 1).await,
        Err(ErrorCode::AvatarTooLarge { max_bytes })
    );
    let bytes = webp(MAX, 9);
    let avatar = give(&mut alice, address, &bytes).await;
    let served = download(address, Some(&alice.token), &avatar).await;
    assert_eq!(served.body.len(), MAX);
    assert_eq!(served.body, bytes);
    server.shutdown().await;
}

/// F299: a replaced picture leaves the disk, its identifier answers `404`.
#[tokio::test]
async fn a_replaced_picture_leaves_the_disk() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let old = give(&mut alice, address, &png(100, 1)).await;
    let new = give(&mut alice, address, &png(100, 2)).await;
    assert_ne!(old, new);
    assert_eq!(stored_files(data.path()), 1);
    assert_eq!(
        download(address, Some(&alice.token), &old).await.status,
        404
    );
    assert_eq!(
        download(address, Some(&alice.token), &new).await.status,
        200
    );
    // The same content again: a new identifier all the same.
    let again = give(&mut alice, address, &png(100, 2)).await;
    assert_ne!(again, new);
    assert_eq!(
        download(address, Some(&alice.token), &new).await.status,
        404
    );
    server.shutdown().await;
}

/// F299: a picture with the content of the file of a message shares it;
/// the message is still downloaded once the picture is removed.
#[tokio::test]
async fn a_picture_shared_with_a_file_keeps_the_file() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let bytes = png(400, 4);
    let upload = alice.upload(address, general, "moi.png", &bytes).await;
    let message = alice.send(general, None, &[upload]).await.unwrap();
    give(&mut alice, address, &bytes).await;
    assert_eq!(stored_files(data.path()), 1);
    let user = alice.user_id;
    assert_eq!(avatar_common::remove(&mut alice, user).await.0, Ok(()));
    let file = message.content.attachments()[0].id;
    let served = get(address, Some(&alice.token), &format!("/files/{file}")).await;
    assert_eq!(served.status, 200);
    assert_eq!(served.body, bytes);
    assert_eq!(stored_files(data.path()), 1);
    server.shutdown().await;
}

/// F298: `set_avatar` of an upload of another session, of a channel
/// upload, of an unknown one: `unknown_upload`; not received whole:
/// `upload_incomplete`. A picture upload is not a file of a message.
#[tokio::test]
async fn set_avatar_takes_only_a_whole_picture_of_its_session() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let general = alice.channel("général");
    let unknown = Err(ErrorCode::UnknownUpload);
    let bobs = send(&mut bob, address, &png(20, 1)).await;
    assert_eq!(set(&mut alice, bobs).await.0, unknown);
    let channel = alice.upload(address, general, "a.png", &png(20, 2)).await;
    assert_eq!(set(&mut alice, channel).await.0, unknown);
    assert_eq!(
        set(&mut alice, UploadId::new(999).unwrap()).await.0,
        unknown
    );
    let waiting = begin(&mut alice, 20).await.unwrap();
    assert_eq!(
        set(&mut alice, waiting).await.0,
        Err(ErrorCode::UploadIncomplete)
    );
    let picture = send(&mut alice, address, &png(20, 3)).await;
    let attached = alice.send(general, None, &[picture]).await;
    assert_eq!(attached.unwrap_err(), ErrorCode::UnknownUpload);
    assert_eq!(set(&mut alice, picture).await.0, Ok(()));
    // The upload of bob is still his.
    assert_eq!(set(&mut bob, bobs).await.0, Ok(()));
    server.shutdown().await;
}

/// F233: a picture never attached is erased after 10 minutes.
#[tokio::test]
async fn an_unattached_picture_is_erased_after_ten_minutes() {
    let data = tempfile::tempdir().unwrap();
    let clock = Arc::new(ManualClock::new(Timestamp(1_000_000)));
    let server = start_server_with_clock(config(GENERAL), data.path(), clock.clone()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let upload = send(&mut alice, address, &png(30, 1)).await;
    let ttl = i64::try_from(UPLOAD_TTL_SECS).unwrap();
    clock.advance_seconds(ttl - 1);
    alice.begin(general, file("c", 1)).await.unwrap();
    assert_eq!(stored_files(data.path()), 1, "still there just before");
    clock.advance_seconds(1);
    // Sweeps the expired uploads.
    alice.begin(general, file("d", 1)).await.unwrap();
    assert_eq!(stored_files(data.path()), 0);
    assert_eq!(
        set(&mut alice, upload).await.0,
        Err(ErrorCode::UnknownUpload)
    );
    server.shutdown().await;
}

/// F303: no picture without a token, nor with the token of a closed
/// session; any live session reads any picture.
#[tokio::test]
async fn a_picture_needs_a_live_token() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let avatar = give(&mut alice, address, &png(64, 5)).await;
    assert_eq!(download(address, None, &avatar).await.status, 401);
    assert_eq!(
        download(address, Some(&bob.token), &avatar).await.status,
        200
    );
    let token = bob.token;
    drop(bob);
    let mut status = 200;
    for _ in 0..100 {
        status = download(address, Some(&token), &avatar).await.status;
        if status == 401 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(status, 401);
    // A picture is only read.
    let path = format!("/avatars/{}", avatar.as_str());
    assert_eq!(
        put(address, Some(&alice.token), &path, b"x").await.status,
        405
    );
    server.shutdown().await;
}

/// F297: the twelve first bytes, received in two pieces, are read whole.
#[tokio::test]
async fn a_signature_received_in_two_pieces_is_read() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    for (bytes, split) in [(webp(40, 1), 5), (png(40, 2), 1), (jpeg(40, 3), 11)] {
        let upload = begin(&mut alice, bytes.len()).await.unwrap();
        let sent = put_in_two(address, &alice.token, upload, (&bytes, split)).await;
        assert_eq!(sent.status, 204);
        assert_eq!(set(&mut alice, upload).await.0, Ok(()));
    }
    let gif = b"GIF89a\x01\0\x01\0\0\0\0".to_vec();
    let upload = begin(&mut alice, gif.len()).await.unwrap();
    let sent = put_in_two(address, &alice.token, upload, (&gif, 3)).await;
    assert_eq!(sent.status, 204);
    assert_eq!(set(&mut alice, upload).await.0, Err(ErrorCode::NotAnImage));
    server.shutdown().await;
}
