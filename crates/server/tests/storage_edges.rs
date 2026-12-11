//! Storage at its edges against a real server (F238, F258, F259): a
//! content shared by two messages, the total quota on received bytes and
//! thumbnails, a quota beyond what the database holds, the retention pass
//! of a restarted server.

mod common;
mod files_common;
mod raw_common;
mod storage_common;

use std::time::Duration;

use common::{Client, config_with_admin};
use disvoice_protocol::{
    CleanupAction, ErrorCode, QuotaBytes, QuotaScope, Retention, StorageLimits, Timestamp,
};
use files_common::{Session, file, get, image, put, stored_files};
use storage_common::{
    DAY, START, apply, messages_of, messages_until, post, quotas, set_limits, set_retention,
    start_server, start_server_at,
};

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

/// F238: the same content carried by two messages stays on the disk when
/// one of them is cleaned; the other is still downloaded.
#[tokio::test]
async fn a_shared_content_stays_for_the_other_message() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let general = admin.channel("général");
    let first = post(&mut admin, address, general, Some("un"), &[b"pareil"]).await;
    let second = post(&mut admin, address, general, Some("deux"), &[b"pareil"]).await;
    assert_eq!(stored_files(data.path()), 1, "one content on the disk");
    let file_id = first.content.attachments()[0].id;
    apply(&mut admin, CleanupAction::File { file_id })
        .await
        .unwrap();
    assert_eq!(stored_files(data.path()), 1, "still used by the other");
    let kept = second.content.attachments()[0].id;
    let response = get(address, Some(&admin.token), &format!("/files/{kept}")).await;
    assert_eq!(
        (response.status, response.body.as_slice()),
        (200, &b"pareil"[..])
    );
    server.shutdown().await;
}

/// F259: the total quota counts the bytes received, thumbnails included.
#[tokio::test]
async fn the_total_quota_counts_received_bytes_and_thumbnails() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    set_limits(&mut admin, quotas(Some(100), None))
        .await
        .unwrap();
    // 60 bytes received and sent.
    post(&mut alice, address, general, Some("soixante"), &[&[1; 60]]).await;
    // An image of 30 bytes with a thumbnail of 10: exactly full.
    let upload = alice.begin(general, image("a.png", 30, 10)).await.unwrap();
    let path = format!("/uploads/{upload}");
    assert_eq!(
        put(address, Some(&alice.token), &path, &[2; 30])
            .await
            .status,
        204
    );
    let thumbnail = format!("{path}/thumbnail");
    let sent = put(address, Some(&alice.token), &thumbnail, &[3; 10]).await;
    assert_eq!(sent.status, 204);
    let refused = Err(ErrorCode::StorageQuotaReached {
        scope: QuotaScope::Server,
    });
    assert_eq!(alice.begin(general, file("b", 1)).await, refused);
    assert_eq!(alice.begin(general, image("c.png", 1, 1)).await, refused);
    server.shutdown().await;
}

/// The database holds quotas up to 2^63 - 1 bytes: just above is refused
/// as an invalid value, nothing changes.
#[tokio::test]
async fn a_quota_beyond_the_database_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let most = i64::MAX.unsigned_abs();
    let limits = |bytes: u64| StorageLimits {
        member_quota_bytes: Some(QuotaBytes::new(bytes).unwrap()),
        ..quotas(None, None)
    };
    assert_eq!(
        set_limits(&mut admin, limits(most + 1)).await,
        Err(ErrorCode::MalformedMessage)
    );
    assert_eq!(set_limits(&mut admin, limits(most)).await, Ok(()));
    let stored = storage_common::fetch(&mut admin).await.unwrap().limits;
    assert_eq!(stored, limits(most));
    server.shutdown().await;
}

/// F258: a server restarted with messages already too old removes them at
/// its startup pass, the only one with a zero period.
#[tokio::test]
async fn the_startup_pass_removes_what_aged_while_stopped() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = || config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let general = admin.channel("général");
    post(&mut admin, address, general, Some("vieux"), &[b"x"]).await;
    let week = (Retention::Days7, Retention::Days7);
    set_retention(&mut admin, general, week).await.unwrap();
    server.shutdown().await;
    let later = Timestamp(START.0 + 8 * DAY * 1000);
    let (server, _clock) = start_server_at(config(), data.path(), later, Duration::ZERO).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    messages_until(&mut admin, general, 0).await;
    assert_eq!(messages_of(&mut admin, general).await, 0);
    assert_eq!(stored_files(data.path()), 0);
    server.shutdown().await;
}
