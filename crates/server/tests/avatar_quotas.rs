//! Profile pictures and the quotas against a real server (T108, F259,
//! F299): the picture counts for its member and for the server, the one it
//! replaces does not count against it, admins have no member quota, two
//! uploads at once never both pass, and the storage shows their weight.

mod avatar_common;
mod common;
mod files_common;
mod raw_common;
mod storage_common;

use avatar_common::{GENERAL, announced, begin, give, png, webp};
use common::{Client, config_with_admin};
use disvoice_protocol::{
    BeginUpload, ClientMessage, ErrorCode, FileRequest, QuotaScope, RequestId, ServerMessage,
    UploadTarget,
};
use files_common::{Session, file};
use raw_common::Received;
use storage_common::{fetch, post, quotas, set_limits, start_server};

fn reached(scope: QuotaScope) -> ErrorCode {
    ErrorCode::StorageQuotaReached { scope }
}

/// F299: the member quota counts the files and the picture of the member;
/// a new picture is counted without the one it replaces; just at the quota
/// accepted, one byte more refused, with and without a picture in place.
#[tokio::test]
async fn the_member_quota_counts_the_picture_but_not_the_one_it_replaces() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    set_limits(&mut admin, quotas(None, Some(1000)))
        .await
        .unwrap();
    post(&mut alice, address, general, None, &[&[1; 400]]).await;
    // Without a picture: 400 of files.
    assert_eq!(
        begin(&mut alice, 601).await,
        Err(reached(QuotaScope::Member))
    );
    give(&mut alice, address, &png(600, 1)).await;
    // With a picture of 600 in place: it does not count against the next.
    assert_eq!(
        begin(&mut alice, 601).await,
        Err(reached(QuotaScope::Member))
    );
    give(&mut alice, address, &png(600, 2)).await;
    // But it counts for the files.
    assert_eq!(
        alice.begin(general, file("a", 1)).await,
        Err(reached(QuotaScope::Member))
    );
    // A smaller picture frees room.
    give(&mut alice, address, &png(599, 3)).await;
    assert!(alice.begin(general, file("b", 1)).await.is_ok());
    server.shutdown().await;
}

/// F259, F299: an admin has no member quota for a picture either; the total
/// quota binds everyone.
#[tokio::test]
async fn an_admin_has_no_member_quota_for_a_picture() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    set_limits(&mut admin, quotas(Some(2000), Some(10)))
        .await
        .unwrap();
    assert_eq!(
        begin(&mut alice, 11).await,
        Err(reached(QuotaScope::Member))
    );
    give(&mut admin, address, &png(1000, 1)).await;
    assert_eq!(
        begin(&mut admin, 1001).await,
        Err(reached(QuotaScope::Server))
    );
    server.shutdown().await;
}

/// F259, F299: the total quota counts the pictures on the disk, the one
/// about to be replaced included, and their pending uploads.
#[tokio::test]
async fn the_total_quota_counts_pictures() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let general = bob.channel("général");
    set_limits(&mut admin, quotas(Some(1000), None))
        .await
        .unwrap();
    give(&mut alice, address, &png(600, 1)).await;
    assert_eq!(
        bob.begin(general, file("a", 401)).await,
        Err(reached(QuotaScope::Server))
    );
    assert_eq!(
        begin(&mut alice, 401).await,
        Err(reached(QuotaScope::Server))
    );
    assert!(begin(&mut bob, 400).await.is_ok(), "exactly full");
    assert_eq!(begin(&mut alice, 1).await, Err(reached(QuotaScope::Server)));
    server.shutdown().await;
}

/// F259: two pictures asked at once by two members under a total quota
/// that accepts only one: exactly one passes.
#[tokio::test]
async fn two_pictures_at_once_under_a_quota_for_one() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    set_limits(&mut admin, quotas(Some(1000), None))
        .await
        .unwrap();
    let (first, second) = tokio::join!(begin(&mut alice, 600), begin(&mut bob, 600));
    let answers = [first, second];
    let passed = answers.iter().filter(|answer| answer.is_ok()).count();
    assert_eq!(passed, 1, "{answers:?}");
    assert!(answers.contains(&Err(reached(QuotaScope::Server))));
    server.shutdown().await;
}

/// F259: two pictures asked back to back by one member, the second sent
/// before the answer to the first, under a member quota that accepts only
/// one: the first upload, still pending, counts against the second. They
/// cannot be truly simultaneous: an identity has one session, a new one
/// replaces the old, and a session handles its frames in order; the
/// transaction that checks and reserves is the one tested at once above.
#[tokio::test]
async fn two_pictures_back_to_back_under_a_member_quota_for_one() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    set_limits(&mut admin, quotas(None, Some(1000)))
        .await
        .unwrap();
    // Two frames sent back to back, before any answer.
    for id in [900, 901] {
        let begin = BeginUpload::new(UploadTarget::Avatar, announced(600)).unwrap();
        let request = ClientMessage::Files(FileRequest::BeginUpload(begin));
        carol.raw.send(id, request).await;
    }
    let mut answers = Vec::new();
    while answers.len() < 2 {
        let Received::Message(message) = carol.raw.receive().await else {
            panic!("connection closed");
        };
        match *message {
            ServerMessage::Ack {
                request_id: RequestId(900 | 901),
            } => answers.push(Ok(())),
            ServerMessage::Error {
                request_id: Some(RequestId(900 | 901)),
                error,
            } => answers.push(Err(error)),
            _ => {}
        }
    }
    assert!(answers.contains(&Ok(())), "{answers:?}");
    assert!(
        answers.contains(&Err(reached(QuotaScope::Member))),
        "{answers:?}"
    );
    server.shutdown().await;
}

/// F255, F299: the storage gives the weight of the pictures, each content
/// once, counted in the files too; a replaced picture leaves it.
#[tokio::test]
async fn the_storage_counts_the_pictures() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    assert_eq!(fetch(&mut admin).await.unwrap().avatars_bytes, 0);
    give(&mut alice, address, &png(600, 1)).await;
    give(&mut bob, address, &png(600, 1)).await;
    give(&mut admin, address, &webp(300, 2)).await;
    let report = fetch(&mut admin).await.unwrap();
    assert_eq!(report.avatars_bytes, 900, "a shared content counts once");
    assert_eq!(report.files_bytes, 900);
    give(&mut bob, address, &png(100, 3)).await;
    assert_eq!(fetch(&mut admin).await.unwrap().avatars_bytes, 1000);
    give(&mut alice, address, &png(100, 4)).await;
    let report = fetch(&mut admin).await.unwrap();
    assert_eq!(report.avatars_bytes, 500);
    assert_eq!(report.files_bytes, 500);
    server.shutdown().await;
}
