//! F179: the arrangement of "Your servers" is written in `library.json`,
//! next to `servers.json`, then read back on restart.

use std::time::Duration;

use disvoice_protocol::Nickname;

use super::super::AppHandle;
use super::WAIT;
use super::interface::launch;
use crate::app::intent::{Intent, LibraryIntent};
use crate::app::library::{LIBRARY_FILE, Library, SortMode};
use crate::app::view::{AppView, LibraryView, MainView};
use crate::server_list::{SavedServer, ServerList};

/// Two servers in the list, which do not answer: they stay
/// displayed, not connected.
fn two_servers(dir: &std::path::Path) {
    let mut list = ServerList::default();
    for address in ["127.0.0.1:9", "127.0.0.1:19"] {
        list.add(SavedServer {
            address: address.parse().expect("adresse"),
            nickname: Nickname::new("alice").expect("pseudo"),
        });
    }
    list.save(dir).expect("list saved");
}

fn library(view: &AppView) -> Option<LibraryView> {
    match &view.main {
        MainView::Servers(library) => Some((**library).clone()),
        MainView::Empty | MainView::Home(_) | MainView::Offline(_) | MainView::Server(_) => None,
    }
}

/// Opens "Your servers" and waits for its two cards to be there.
async fn open_library(app: &AppHandle) -> LibraryView {
    assert!(app.send(Intent::OpenServers));
    let mut views = app.views();
    views
        .wait_for(|view| library(view).is_some_and(|library| library.unfiled.len() == 2))
        .await
        .map(|view| library(&view))
        .expect("engine stopped")
        .expect("« Vos serveurs »")
}

#[tokio::test]
async fn the_library_survives_a_restart() {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    two_servers(dir.path());
    let app = launch(dir.path(), "fr-FR").await;
    let shown = open_library(&app).await;
    let second = shown
        .unfiled
        .iter()
        .find(|card| card.name == "127.0.0.1:19")
        .expect("carte")
        .server;
    assert!(app.send(Intent::Library(LibraryIntent::ToggleFavorite(second))));
    assert!(app.send(Intent::Library(LibraryIntent::Sort(SortMode::Name))));
    let deadline = tokio::time::Instant::now() + WAIT;
    while Library::load(dir.path())
        .ok()
        .is_none_or(|saved| saved.sort() != SortMode::Name)
    {
        assert!(tokio::time::Instant::now() < deadline, "arrangement saved");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    app.shutdown().await;

    let app = launch(dir.path(), "fr-FR").await;
    let shown = open_library(&app).await;
    assert_eq!(shown.sort, SortMode::Name);
    let favorites: Vec<&str> = shown
        .favorites
        .iter()
        .map(|card| card.name.as_str())
        .collect();
    assert_eq!(favorites, ["127.0.0.1:19"]);
    app.shutdown().await;
}

/// A `library.json` that cannot be written (here, a folder in its
/// place): a banner says so, the arrangement stays applied on screen.
#[tokio::test]
async fn a_failed_save_shows_a_notice() {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    two_servers(dir.path());
    let blocker = dir.path().join(LIBRARY_FILE);
    std::fs::create_dir(&blocker).expect("folder in place of the file");
    std::fs::write(blocker.join("occupé"), "").expect("non-empty folder");
    let app = launch(dir.path(), "fr-FR").await;
    let shown = open_library(&app).await;
    let first = shown.unfiled[0].server;
    assert!(app.send(Intent::Library(LibraryIntent::ToggleFavorite(first))));
    let mut views = app.views();
    let view = views
        .wait_for(|view| view.notice.is_some())
        .await
        .map(|view| (*view).clone())
        .expect("engine stopped");
    let notice = view.notice.as_deref().unwrap_or_default();
    assert!(
        notice.starts_with("Rangement des serveurs non enregistré"),
        "{notice}"
    );
    assert_eq!(library(&view).expect("onglet").favorites.len(), 1);
    app.shutdown().await;
}
