//! The theme of the server and the storage, against a real server (T198,
//! F512, F513): its image counts in the total quota and in no member quota,
//! no cleanup nor retention touches it, it goes through a restart, an older
//! format and a restored database, and the configuration does not know it.

mod avatar_common;
mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod retention_common;
mod server_theme_common;
mod storage_common;

use std::net::SocketAddr;
use std::path::Path;

use avatar_common::GENERAL;
use common::{Client, config_with_admin};
use direct_common::direct_with;
use disvoice_client_core::Role;
use disvoice_protocol::{
    CleanupAction, ClientMessage, ConfigEvent, ConfigRequest, ConfigRevision, Days, DeletionPolicy,
    ErrorCode, QuotaScope, Retention, ServerMessage, ThemeId,
};
use files_common::{Session, file, get, stored_files};
use server_theme_common::{
    assert_theme, bare, begin, changes, download, fetch as fetch_theme, fetch_after, give,
    heavy_png, pictured, png, remove, send, set,
};
use storage_common::{DAY, apply, fetch, post, quotas, set_limits, set_retention, start_server};

fn reached(scope: QuotaScope) -> ErrorCode {
    ErrorCode::StorageQuotaReached { scope }
}

/// F512, F259: exactly full accepted, one byte more refused, the image in
/// place counted for the next one; a quota lowered after the upload refuses
/// the import; the theme stays each time.
#[tokio::test]
async fn the_total_quota_counts_the_image() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let general = bob.channel("général");
    let full = Err(reached(QuotaScope::Server));
    let limit = async |root: &mut Session, total| {
        let limits = quotas(Some(total), None);
        set_limits(root, limits).await.unwrap();
    };
    limit(&mut root, 1_000).await;
    post(&mut bob, address, general, None, &[&[1; 400]]).await;
    assert_eq!(begin(&mut root, 601).await, full);
    let image = heavy_png(600, 1);
    let theme = give(&mut root, address, "Braise", Some(&image)).await;
    assert_eq!(begin(&mut root, 1).await, full);
    assert_eq!(bob.begin(general, file("a", 1)).await, full);
    let report = fetch(&mut root).await.unwrap();
    assert_eq!(report.server_theme_bytes, 600);
    assert_eq!((report.files_bytes, report.server_photo_bytes), (1_000, 0));

    limit(&mut root, 2_000).await;
    let upload = send(&mut root, address, &heavy_png(700, 2)).await;
    limit(&mut root, 1_699).await;
    let values = pictured("Givre");
    let refused = set(&mut root, &values, Some(upload)).await.0;
    assert_eq!(refused, Err(reached(QuotaScope::Server)));
    let kept = (theme, &*pictured("Braise"));
    assert_theme(&mut bob, address, kept, Some(&image)).await;
    limit(&mut root, 1_700).await;
    assert_eq!(set(&mut root, &values, Some(upload)).await.0, Ok(()));
    let report = fetch(&mut root).await.unwrap();
    assert_eq!(
        (report.server_theme_bytes, report.files_bytes),
        (700, 1_100)
    );
    assert_eq!(remove(&mut root).await.0, Ok(()));
    let report = fetch(&mut root).await.unwrap();
    assert_eq!((report.server_theme_bytes, report.files_bytes), (0, 400));
    server.shutdown().await;
}

/// F512: the image sent by an admin who becomes a member again counts in no
/// member quota.
#[tokio::test]
async fn the_image_counts_in_no_member_quota() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let limits = quotas(None, Some(1_000));
    set_limits(&mut root, limits).await.unwrap();
    let user_id = alice.user_id;
    let role = |role| common::roles::set_role(user_id, role);
    assert_eq!(root.ask(role(Role::Admin)).await.0, Ok(()));
    give(&mut alice, address, "Braise", Some(&heavy_png(900, 1))).await;
    assert_eq!(root.ask(role(Role::Member)).await.0, Ok(()));
    let over = alice.begin(general, file("b", 1_001)).await;
    assert_eq!(over, Err(reached(QuotaScope::Member)));
    post(&mut alice, address, general, None, &[&[3; 1_000]]).await;
    server.shutdown().await;
}

/// F512, F256, F258, F368, F370: every cleanup and every retention remove
/// files sharing the content of the image; the theme stays whole.
#[tokio::test]
async fn cleanups_and_retention_leave_the_theme() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let general = alice.channel("général");
    let shared = png(5);
    let theme = give(&mut root, address, "Braise", Some(&shared)).await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let posted = post(&mut alice, address, general, Some("a"), &[&shared]).await;
    post(&mut alice, address, general, Some("b"), &[&shared]).await;
    post(&mut alice, address, place, Some("c"), &[&shared]).await;
    assert_eq!(stored_files(data.path()), 1, "one content for all");
    let file_id = posted.content.attachments()[0].id;
    let days = Days::new(1).unwrap();
    let channel_id = general;
    clock.advance_seconds(2 * DAY);
    for cleanup in [
        CleanupAction::File { file_id },
        CleanupAction::ChannelFiles { channel_id },
        CleanupAction::FilesOlderThan { days },
        CleanupAction::DirectMessagesOlderThan { days },
        CleanupAction::ChannelMessages { channel_id },
    ] {
        apply(&mut root, cleanup).await.unwrap();
        intact(&mut root, address, theme, &shared).await;
    }
    let last = post(&mut alice, address, general, Some("d"), &[&shared]).await;
    let week = (Retention::Days7, Retention::Days7);
    set_retention(&mut root, general, week).await.unwrap();
    clock.advance_seconds(8 * DAY);
    root.wait_for(
        |m| matches!(m, ServerMessage::MessageDeleted { message_id, .. } if *message_id == last.id),
    )
    .await;
    intact(&mut root, address, theme, &shared).await;
    post(&mut alice, address, place, Some("e"), &[&shared]).await;
    let kept = retention_common::apply_keep(&mut root, "7", DeletionPolicy::Allow).await;
    assert!(kept.is_ok(), "{kept:?}");
    clock.advance_seconds(8 * DAY);
    retention_common::direct_messages_until(&mut root, 0).await;
    intact(&mut root, address, theme, &shared).await;
    assert_eq!(stored_files(data.path()), 1);
    server.shutdown().await;
}

/// The theme `Braise` is read, its image served whole and weighed.
async fn intact(root: &mut Session, server: SocketAddr, theme: ThemeId, image: &[u8]) {
    assert_theme(root, server, (theme, &pictured("Braise")), Some(image)).await;
    let report = fetch(root).await.unwrap();
    assert_eq!(report.server_theme_bytes, image.len() as u64);
}

/// F512: a file and a profile picture share the content of the image:
/// removing then replacing the theme leaves them whole.
#[tokio::test]
async fn a_shared_content_outlives_the_theme() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let shared = png(9);
    let message = post(&mut alice, address, general, None, &[&shared]).await;
    let path = format!("/files/{}", message.content.attachments()[0].id);
    let avatar = avatar_common::give(&mut alice, address, &shared).await;
    give(&mut root, address, "Braise", Some(&shared)).await;
    // The same theme and the same image again: another identifier, one file.
    let again = give(&mut root, address, "Braise", Some(&shared)).await;
    assert_eq!(stored_files(data.path()), 1);
    let served = download(address, Some(&root.token), again).await;
    assert_eq!((served.status, served.body), (200, shared.clone()));
    assert_eq!(remove(&mut root).await.0, Ok(()));
    give(&mut root, address, "Braise", Some(&shared)).await;
    give(&mut root, address, "Givre", Some(&png(10))).await;
    let read = get(address, Some(&alice.token), &path).await;
    assert_eq!((read.status, &read.body), (200, &shared));
    let read = avatar_common::download(address, Some(&alice.token), &avatar).await;
    assert_eq!((read.status, &read.body), (200, &shared));
    assert_eq!(stored_files(data.path()), 2);
    server.shutdown().await;
}

/// Changes the database of a stopped server by hand.
fn edit(data: &Path, sql: &str) {
    let database = rusqlite::Connection::open(data.join("disvoice.sqlite")).unwrap();
    database.execute_batch(sql).unwrap();
}

/// F512, F513: the theme goes through a restart under the same identifier,
/// an upload left pending does not; a theme of an older format, already
/// stored, is served as it is, image included.
#[tokio::test]
async fn a_theme_goes_through_restarts_and_formats() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let config = || config_with_admin(&admin, GENERAL);
    let (server, _clock) = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let image = png(1);
    let theme = give(&mut root, address, "Braise", Some(&image)).await;
    send(&mut root, address, &png(2)).await;
    assert_eq!(stored_files(data.path()), 2);
    server.shutdown().await;

    let (server, _clock) = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    assert_eq!(root.server.theme, Some(theme));
    let values = pictured("Braise");
    assert_theme(&mut root, address, (theme, &values), Some(&image)).await;
    assert_eq!(stored_files(data.path()), 1, "the pending upload is gone");
    server.shutdown().await;

    let old = "format = 0\nname = \"Vieux\"\n";
    edit(
        data.path(),
        &format!("UPDATE server_theme SET theme_values = '{old}'"),
    );
    let (server, _clock) = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    assert_eq!(root.server.theme, Some(theme));
    assert_theme(&mut root, address, (theme, old), Some(&image)).await;
    // Imported today, the same values are refused.
    let refused = set(&mut root, old, None).await.0;
    assert_eq!(refused, Err(ErrorCode::InvalidTheme));
    assert_theme(&mut root, address, (theme, old), Some(&image)).await;
    server.shutdown().await;
}

/// `backups/` copies the database alone: restored, it may name an image the
/// disk no longer has. The values are served, the image is not found, and
/// importing the same theme again repairs it.
#[tokio::test]
async fn a_restored_database_may_miss_the_image() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let config = || config_with_admin(&admin, GENERAL);
    let (server, _clock) = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let image = png(1);
    let theme = give(&mut root, address, "Braise", Some(&image)).await;
    server.shutdown().await;
    std::fs::remove_dir_all(data.path().join("files")).unwrap();

    let (server, _clock) = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    assert_eq!(root.server.theme, Some(theme));
    let values = fetch_theme(&mut root).await.unwrap().values;
    assert_eq!(values.as_str(), pictured("Braise"));
    let served = download(address, Some(&root.token), theme).await;
    assert_eq!(served.status, 404);
    let again = give(&mut root, address, "Braise", Some(&image)).await;
    let served = download(address, Some(&root.token), again).await;
    assert_eq!((served.status, served.body), (200, image));
    server.shutdown().await;
}

/// Text of the configuration, as `get_config` gives it, and its revision.
async fn configuration(root: &mut Session) -> (String, ConfigRevision) {
    let wanted = |message: &ServerMessage| match message {
        ServerMessage::Config(ConfigEvent::Config { toml, revision }) => {
            Some((toml.as_str().to_owned(), *revision))
        }
        _ => None,
    };
    let request = ClientMessage::Config(ConfigRequest::GetConfig);
    let (answer, before) = root.ask(request).await;
    assert_eq!(answer, Ok(()));
    if let Some(found) = before.iter().find_map(wanted) {
        return found;
    }
    let message = root.wait_for(|message| wanted(message).is_some()).await;
    wanted(&message).unwrap()
}

/// F512, F80: the configuration file says nothing of the theme: a theme
/// changes neither its text nor its revision, and applying a configuration
/// leaves the theme alone.
#[tokio::test]
async fn the_configuration_does_not_know_the_theme() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let before = configuration(&mut root).await;
    let theme = give(&mut root, address, "Braise", None).await;
    let after = configuration(&mut root).await;
    assert_eq!(after, before);
    let text = after.0.to_lowercase();
    for word in ["theme", "thème"] {
        assert!(!text.contains(word), "{text}");
    }
    let renamed = |toml: &str| toml.replacen("name = \"", "name = \"Autre ", 1);
    let applied = blocking_common::apply_edited(&mut root, renamed).await;
    assert!(!applied.is_empty());
    let (_, heard) = fetch_after(&mut root).await;
    assert_eq!(changes(&heard), []);
    assert_theme(&mut root, address, (theme, &bare("Braise")), None).await;
    server.shutdown().await;
}
