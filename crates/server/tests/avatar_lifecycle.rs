//! Profile pictures through the life of the storage, against a real server
//! (T108, F299, F256, F258): a cleanup or the retention never touches a
//! picture, even one sharing its content with a removed file; a restart
//! keeps every picture and erases only what nothing references.

mod avatar_common;
mod common;
mod files_common;
mod raw_common;
mod storage_common;

use avatar_common::{GENERAL, download, give, jpeg, png, send};
use common::{Client, config_with_admin};
use disvoice_protocol::{CleanupAction, Days, Retention, ServerMessage};
use files_common::{Session, stored_files};
use storage_common::{DAY, apply, post, set_retention, start_server};

/// F256, F258, F299: removing the files of a channel, the files older than
/// a day, then the messages by retention leaves the pictures, the one that
/// shares the content of a removed file included.
#[tokio::test]
async fn cleanup_and_retention_leave_pictures_intact() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, clock) =
        start_server(config_with_admin(&admin_client, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let shared = png(200, 1);
    post(&mut alice, address, general, Some("a"), &[&shared]).await;
    let alice_picture = give(&mut alice, address, &shared).await;
    let admin_picture = give(&mut admin, address, &jpeg(300, 2)).await;
    assert_eq!(stored_files(data.path()), 2);

    let channel_id = general;
    apply(&mut admin, CleanupAction::ChannelFiles { channel_id })
        .await
        .unwrap();
    post(&mut alice, address, general, Some("b"), &[b"autre"]).await;
    clock.advance_seconds(2 * DAY);
    let days = Days::new(1).unwrap();
    let older = apply(&mut admin, CleanupAction::FilesOlderThan { days }).await;
    assert_eq!(older.unwrap().files, 1);
    let week = (Retention::Days7, Retention::Days7);
    set_retention(&mut admin, general, week).await.unwrap();
    clock.advance_seconds(8 * DAY);
    admin
        .wait_for(|m| matches!(m, ServerMessage::HistoryReset { .. }))
        .await;

    for (picture, size) in [(&alice_picture, 200), (&admin_picture, 300)] {
        let served = download(address, Some(&alice.token), picture).await;
        assert_eq!((served.status, served.body.len()), (200, size));
    }
    assert_eq!(stored_files(data.path()), 2);
    server.shutdown().await;
}

/// F299, F233: after a restart, the pictures are served under the same
/// identifiers and in the lists; the pending picture upload, left by a stop
/// with its session open, is erased at startup, and nothing else.
#[tokio::test]
async fn a_restart_keeps_the_pictures() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let alice_client = Client::new();
    let config = || config_with_admin(&admin_client, GENERAL);
    let (server, _clock) = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let picture = give(&mut alice, address, &png(100, 1)).await;
    let first = give(&mut admin, address, &png(100, 2)).await;
    let kept = give(&mut admin, address, &png(100, 3)).await;
    send(&mut alice, address, &png(100, 4)).await;
    assert_eq!(stored_files(data.path()), 3);
    // Stopped with the sessions open: the end of a session does not erase
    // the pending upload, the startup does.
    server.shutdown().await;
    assert_eq!(stored_files(data.path()), 3, "still there after the stop");
    drop((alice, admin));

    let (server, _clock) = start_server(config(), data.path()).await;
    let address = server.local_addr();
    assert_eq!(stored_files(data.path()), 2, "the pending upload is erased");
    let alice = Session::open(address, &alice_client, "alice").await;
    let listed = alice
        .server
        .users
        .iter()
        .find(|u| u.user_id == alice.user_id);
    assert_eq!(listed.and_then(|u| u.avatar.clone()), Some(picture.clone()));
    for id in [&picture, &kept] {
        let served = download(address, Some(&alice.token), id).await;
        assert_eq!((served.status, served.body.len()), (200, 100));
    }
    assert_eq!(
        download(address, Some(&alice.token), &first).await.status,
        404
    );
    server.shutdown().await;
}
