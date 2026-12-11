//! Quotas and maximum size against a real server (F234, F259): each limit
//! tried just at and just above, pending uploads counted, two uploads at
//! once under a quota that accepts one, admins without member quota,
//! settings reserved to admins and broadcast to everyone.

mod common;
mod files_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use disvoice_protocol::{
    ErrorCode, FileLimits, MaxFileSize, QuotaScope, ServerMessage, StorageLimits,
};
use files_common::{Session, file};
use storage_common::{fetch, quotas, set_limits, start_server};

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

fn reached(scope: QuotaScope) -> Result<disvoice_protocol::UploadId, ErrorCode> {
    Err(ErrorCode::StorageQuotaReached { scope })
}

/// F259: the total quota accepts what fills it exactly, refuses one byte
/// more; pending uploads count, even those of another member.
#[tokio::test]
async fn the_total_quota_counts_pending_uploads() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let general = alice.channel("général");
    set_limits(&mut admin, quotas(Some(1000), None))
        .await
        .unwrap();
    assert!(alice.begin(general, file("a", 600)).await.is_ok());
    assert!(bob.begin(general, file("b", 399)).await.is_ok());
    assert!(
        alice.begin(general, file("c", 1)).await.is_ok(),
        "exactly full"
    );
    assert_eq!(
        bob.begin(general, file("d", 1)).await,
        reached(QuotaScope::Server)
    );
    // The admin is bound by the total quota too.
    assert_eq!(
        admin.begin(general, file("e", 1)).await,
        reached(QuotaScope::Server)
    );
    server.shutdown().await;
}

/// F259: the member quota counts the files of their messages and their
/// pending uploads; an admin has none.
#[tokio::test]
async fn the_member_quota_spares_admins() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    set_limits(&mut admin, quotas(None, Some(100)))
        .await
        .unwrap();
    let sent = alice.upload(address, general, "a.bin", &[1; 60]).await;
    alice.send(general, Some("voilà"), &[sent]).await.unwrap();
    assert!(alice.begin(general, file("b", 40)).await.is_ok());
    assert_eq!(
        alice.begin(general, file("c", 1)).await,
        reached(QuotaScope::Member)
    );
    assert!(admin.begin(general, file("d", 1000)).await.is_ok());
    server.shutdown().await;
}

/// F259: two uploads asked at once under a quota that accepts only one:
/// exactly one passes.
#[tokio::test]
async fn two_uploads_at_once_under_a_quota_for_one() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let general = alice.channel("général");
    set_limits(&mut admin, quotas(Some(1000), None))
        .await
        .unwrap();
    let (first, second) = tokio::join!(
        alice.begin(general, file("a", 600)),
        bob.begin(general, file("b", 600))
    );
    let passed = [first.is_ok(), second.is_ok()];
    assert_eq!(passed.iter().filter(|ok| **ok).count(), 1, "{passed:?}");
    let refused = if first.is_ok() { second } else { first };
    assert_eq!(refused, reached(QuotaScope::Server));
    server.shutdown().await;
}

/// F259, F234: the maximum size is set by an admin, broadcast to everyone
/// and applied at once; a member may neither set it nor see the storage.
#[tokio::test]
async fn the_maximum_size_is_set_by_an_admin() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let one_mib = MaxFileSize::new(1024 * 1024).unwrap();
    let limits = StorageLimits {
        max_file_bytes: one_mib,
        ..quotas(None, None)
    };
    assert_eq!(
        set_limits(&mut alice, limits).await,
        Err(ErrorCode::Forbidden)
    );
    assert_eq!(fetch(&mut alice).await, Err(ErrorCode::Forbidden));
    set_limits(&mut admin, limits).await.unwrap();
    let changed = alice
        .wait_for(|m| matches!(m, ServerMessage::FileLimitsChanged { .. }))
        .await;
    let expected = FileLimits {
        max_file_bytes: one_mib,
    };
    assert!(matches!(changed, ServerMessage::FileLimitsChanged { limits } if limits == expected));
    assert!(alice.begin(general, file("a", 1024 * 1024)).await.is_ok());
    assert_eq!(
        alice.begin(general, file("b", 1024 * 1024 + 1)).await,
        Err(ErrorCode::FileTooLarge { max_bytes: one_mib })
    );
    let report = fetch(&mut admin).await.unwrap();
    assert_eq!(report.limits, limits);
    // A new session reads the new limit in its welcome.
    let carol = Session::open(address, &Client::new(), "carol").await;
    assert_eq!(carol.server.file_limits, expected);
    server.shutdown().await;
}
