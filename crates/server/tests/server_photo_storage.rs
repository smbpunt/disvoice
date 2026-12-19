//! The picture of the server and the storage, against a real server (T128,
//! F365): it counts in the total quota and in no member quota, the storage
//! gives its weight, and no cleanup nor retention touches it, even when it
//! shares its content with the files they remove.

mod avatar_common;
mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod retention_common;
mod server_photo_common;
mod storage_common;

use avatar_common::{GENERAL, download, png};
use common::{Client, config_with_admin};
use direct_common::direct_with;
use disvoice_protocol::{
    CleanupAction, ClientMessage, Days, DeletionPolicy, ErrorCode, QuotaScope, Retention, Role,
    ServerMessage,
};
use files_common::{Session, file, stored_files};
use server_photo_common::{begin, give};
use storage_common::{DAY, apply, fetch, post, quotas, set_limits, set_retention, start_server};

fn reached(scope: QuotaScope) -> ErrorCode {
    ErrorCode::StorageQuotaReached { scope }
}

/// F365, F259: the total quota counts the picture and its upload: exactly
/// full accepted, one byte more refused; a picture in place counts for the
/// next one, and the storage gives its weight apart from the profile
/// pictures.
#[tokio::test]
async fn the_total_quota_counts_the_picture() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let general = bob.channel("général");
    set_limits(&mut root, quotas(Some(1000), None))
        .await
        .unwrap();
    post(&mut bob, address, general, None, &[&[1; 400]]).await;
    assert_eq!(
        begin(&mut root, 601).await,
        Err(reached(QuotaScope::Server))
    );
    give(&mut root, address, &png(600, 1)).await;
    assert_eq!(begin(&mut root, 1).await, Err(reached(QuotaScope::Server)));
    assert_eq!(
        bob.begin(general, file("a", 1)).await,
        Err(reached(QuotaScope::Server))
    );
    let report = fetch(&mut root).await.unwrap();
    assert_eq!(report.server_photo_bytes, 600);
    assert_eq!(report.avatars_bytes, 0);
    assert_eq!(report.files_bytes, 1000);
    server.shutdown().await;
}

/// F365: the picture sent by an admin who becomes a member again counts in
/// no member quota: their whole quota is still free for their files.
#[tokio::test]
async fn the_picture_counts_in_no_member_quota() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    set_limits(&mut root, quotas(None, Some(1000)))
        .await
        .unwrap();
    let user_id = alice.user_id;
    let role = |role| ClientMessage::SetRole { user_id, role };
    let promote = role(Role::Admin);
    assert_eq!(root.ask(promote).await.0, Ok(()));
    alice
        .wait_for(|m| {
            matches!(
                m,
                ServerMessage::RoleChanged {
                    role: Role::Admin,
                    ..
                }
            )
        })
        .await;
    give(&mut alice, address, &png(900, 2)).await;
    assert_eq!(root.ask(role(Role::Member)).await.0, Ok(()));
    alice
        .wait_for(|m| {
            matches!(
                m,
                ServerMessage::RoleChanged {
                    role: Role::Member,
                    ..
                }
            )
        })
        .await;
    assert_eq!(
        alice.begin(general, file("b", 1001)).await,
        Err(reached(QuotaScope::Member))
    );
    let bytes = [3; 1000];
    post(&mut alice, address, general, None, &[&bytes]).await;
    server.shutdown().await;
}

/// F365, F256, F258, F368, F370: every cleanup, the retention of a channel
/// and that of the direct messages remove files sharing the content of the
/// picture, in a channel and in a direct message; the picture stays served, weighed and on the disk.
#[tokio::test]
async fn cleanups_and_retention_leave_the_picture() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let general = alice.channel("général");
    let shared = png(300, 5);
    let photo = give(&mut root, address, &shared).await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let posted = post(&mut alice, address, general, Some("a"), &[&shared]).await;
    post(&mut alice, address, general, Some("b"), &[&shared]).await;
    post(&mut alice, address, place, Some("c"), &[&shared]).await;
    assert_eq!(stored_files(data.path()), 1, "one content for all");
    let file_id = posted.content.attachments()[0].id;
    let days = Days::new(1).unwrap();
    clock.advance_seconds(2 * DAY);
    let cleanups = [
        CleanupAction::File { file_id },
        CleanupAction::ChannelFiles {
            channel_id: general,
        },
        CleanupAction::FilesOlderThan { days },
        CleanupAction::DirectMessagesOlderThan { days },
        CleanupAction::ChannelMessages {
            channel_id: general,
        },
    ];
    for cleanup in cleanups {
        apply(&mut root, cleanup).await.unwrap();
        intact(&mut root, address, (&photo, &shared)).await;
    }
    let last = post(&mut alice, address, general, Some("d"), &[&shared]).await;
    let week = (Retention::Days7, Retention::Days7);
    set_retention(&mut root, general, week).await.unwrap();
    clock.advance_seconds(8 * DAY);
    root.wait_for(
        |m| matches!(m, ServerMessage::MessageDeleted { message_id, .. } if *message_id == last.id),
    )
    .await;
    intact(&mut root, address, (&photo, &shared)).await;
    post(&mut alice, address, place, Some("e"), &[&shared]).await;
    let kept = retention_common::apply_keep(&mut root, "7", DeletionPolicy::Allow).await;
    assert!(kept.is_ok(), "{kept:?}");
    clock.advance_seconds(8 * DAY);
    retention_common::direct_messages_until(&mut root, 0).await;
    intact(&mut root, address, (&photo, &shared)).await;
    assert_eq!(fetch(&mut root).await.unwrap().direct_messages.files, 0);
    server.shutdown().await;
}

/// The picture is served whole and weighed.
async fn intact(
    root: &mut Session,
    address: std::net::SocketAddr,
    (photo, bytes): (&disvoice_protocol::AvatarId, &[u8]),
) {
    let served = download(address, Some(&root.token), photo).await;
    assert_eq!((served.status, served.body.as_slice()), (200, bytes));
    let report = fetch(root).await.unwrap();
    assert_eq!(report.server_photo_bytes, bytes.len() as u64);
}
