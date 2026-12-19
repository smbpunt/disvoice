//! Profile pictures and the sessions, against a real server (F300): a
//! picture saved before Alice connects, or wanted again while her
//! connection comes back, is fetched once her file session is open.

use super::photos::{member_photo, my_tab, photo_file, save_photo, seen};
use super::{Client, server, server_on, shown};
use crate::app::intent::{FilesIntent, Intent, SettingsTab};
use crate::app::view::profile::MyProfileView;

/// Bob, alone, saves a picture from his "Profile" tab.
async fn bob_with_a_picture(
    server: &disvoice_server::RunningServer,
    dir: &std::path::Path,
) -> Client {
    let mut bob = Client::launch().await;
    bob.add_server(server, "bob").await;
    bob.send(Intent::OpenSettings);
    bob.send(Intent::ShowSettingsTab(SettingsTab::Profile));
    bob.wait("profile read", |view| {
        my_tab(view).and_then(MyProfileView::parts).is_some()
    })
    .await;
    save_photo(&mut bob, photo_file(dir, "un.jpg", 200)).await;
    bob
}

/// F300: Bob's picture exists before Alice connects: she sees it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_picture_saved_before_the_connection_is_seen() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let files = tempfile::tempdir().expect("temporary folder");
    let bob = bob_with_a_picture(&server, files.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    seen(&mut alice, None).await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F300: pictures shown again while the connection comes back (they
/// were hidden): fetched once the new session is open.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_picture_wanted_during_a_reconnection_is_seen() {
    let data = tempfile::tempdir().expect("temporary folder");
    let first = server(data.path()).await;
    let port = first.local_addr().port();
    let mut alice = Client::launch().await;
    alice.add_server(&first, "alice").await;
    alice.send(Intent::OpenSettings);
    alice.send(Intent::ShowSettingsTab(SettingsTab::Appearance));
    alice.send(Intent::Files(FilesIntent::ToggleProfilePhotos));
    let files = tempfile::tempdir().expect("temporary folder");
    let bob = bob_with_a_picture(&first, files.path()).await;
    alice
        .wait("bob online, in initials", |view| {
            member_photo(view, "bob").is_some_and(|(_, photo)| photo.is_none())
        })
        .await;

    first.shutdown().await;
    alice
        .wait("connection lost", |view| {
            shown(view).is_some_and(|server| server.banner.is_some())
        })
        .await;
    alice.send(Intent::Files(FilesIntent::ToggleProfilePhotos));
    let again = server_on(data.path(), port).await;
    seen(&mut alice, None).await;

    alice.shutdown().await;
    bob.shutdown().await;
    again.shutdown().await;
}
