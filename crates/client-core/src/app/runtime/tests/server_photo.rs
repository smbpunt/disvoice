//! The picture of the server and the purge of the direct messages end to
//! end, against a real server (F361 to F363, F369, F370): Alice, admin,
//! sets the picture from the server menu and Bob sees it change without
//! restarting, kept in his folder and shown again while the server is
//! down; Alice removes it and it leaves Bob's screen and folder. Then the
//! purge of the direct messages is shown before it is confirmed.

use std::path::Path;

use super::admin::{admin_view, redeem};
use super::photos::{drawable, photo_file};
use super::{Client, server, shown};
use crate::address::ServerAddress;
use crate::app::PhotoKey;
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::{
    AdminIntent, AdminTab, CleanupChoice, DirectIntent, Field, Intent, ServerPhotoIntent,
    StorageIntent,
};
use crate::app::server_photos::disk;
use crate::app::view::{AppView, MainView, ModalView, ServerMenuItem, ServerPhotoView};
use crate::servers::ServerId;

fn dialog(view: &AppView) -> Option<&ServerPhotoView> {
    match &view.modal {
        Some(ModalView::ServerPhoto(dialog)) => Some(dialog),
        _ => None,
    }
}

/// The tile of the displayed server names a picture the screen can draw.
fn tile(view: &AppView) -> Option<PhotoKey> {
    shown(view)?.photo.clone().filter(|key| drawable(view, key))
}

fn displayed(client: &Client) -> ServerId {
    shown(&client.views.borrow()).expect("server displayed").id
}

/// Alice, admin, chooses `file` in the dialog of the server menu, then
/// saves it; the dialog closes on the server's `ack`.
async fn set_photo(alice: &mut Client, file: std::path::PathBuf) {
    let server = displayed(alice);
    alice.send(ServerMenuItem::ServerPhoto.intent(server));
    alice
        .wait("dialog open", |view| dialog(view).is_some())
        .await;
    alice.send(Intent::ServerPhoto(ServerPhotoIntent::Chosen(file)));
    alice
        .wait("preview", |view| {
            dialog(view).is_some_and(|dialog| dialog.save.is_some())
        })
        .await;
    alice.send(Intent::ServerPhoto(ServerPhotoIntent::Save));
    alice
        .wait("picture saved", |view| view.modal.is_none())
        .await;
}

/// « Retirer la photo ? », then "Remove".
async fn remove_photo(alice: &mut Client) {
    let server = displayed(alice);
    alice.send(ServerMenuItem::ServerPhoto.intent(server));
    alice
        .wait("removal offered", |view| {
            dialog(view).is_some_and(|dialog| dialog.remove.is_some())
        })
        .await;
    alice.send(Intent::ServerPhoto(ServerPhotoIntent::Remove));
    alice
        .wait("question asked", |view| {
            dialog(view).is_some_and(|dialog| dialog.confirm.is_some())
        })
        .await;
    alice.send(Intent::ServerPhoto(ServerPhotoIntent::ConfirmRemove));
    alice
        .wait("picture removed", |view| view.modal.is_none())
        .await;
}

/// A copy of the client folder `from`, files of the first two levels.
pub(super) fn copied(from: &Path) -> tempfile::TempDir {
    let to = tempfile::tempdir().expect("temporary folder");
    for entry in std::fs::read_dir(from).expect("client folder").flatten() {
        let target = to.path().join(entry.file_name());
        if entry.path().is_dir() {
            std::fs::create_dir_all(&target).expect("folder copied");
            for inner in std::fs::read_dir(entry.path()).expect("folder").flatten() {
                std::fs::copy(inner.path(), target.join(inner.file_name())).expect("copied");
            }
        } else {
            std::fs::copy(entry.path(), &target).expect("file copied");
        }
    }
    to
}

/// F361 to F363: the picture set by Alice reaches Bob live, is kept in his
/// folder and shown by a client launched while the server is down;
/// removed, it leaves Bob's screen and folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_admin_sets_the_picture_and_a_member_sees_it_live() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let address: ServerAddress = format!("127.0.0.1:{}", server.local_addr().port())
        .parse()
        .expect("address");
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    redeem(&mut alice, &token.to_hex()).await;
    assert_eq!(tile(&bob.views.borrow()), None);

    let pictures = tempfile::tempdir().expect("temporary folder");
    set_photo(&mut alice, photo_file(pictures.path(), "un.jpg", 200)).await;
    let first = bob
        .wait("picture seen by bob", |view| tile(view).is_some())
        .await;
    let first = tile(&first).expect("picture");
    alice
        .wait("picture seen by alice", |view| tile(view).is_some())
        .await;
    let kept = disk::path(bob.dir.path(), &address);
    assert!(kept.exists(), "picture kept in bob's folder");

    set_photo(&mut alice, photo_file(pictures.path(), "deux.jpg", 20)).await;
    bob.wait("second picture", |view| {
        tile(view).is_some_and(|key| key != first)
    })
    .await;

    remove_photo(&mut alice).await;
    bob.wait("initials again", |view| {
        shown(view).is_some_and(|server| server.photo.is_none())
    })
    .await;
    bob.wait("file erased", |_| !kept.exists()).await;

    // Set again, then the server stops: a client launched on a copy of
    // Bob's folder shows it on its "Your servers" card.
    set_photo(&mut alice, photo_file(pictures.path(), "trois.jpg", 90)).await;
    bob.wait("third picture", |view| tile(view).is_some()).await;
    bob.wait("file written", |_| kept.exists()).await;
    alice.shutdown().await;
    server.shutdown().await;
    let mut offline =
        Client::launch_in(copied(bob.dir.path()), AudioPrefs::default(), None, None).await;
    offline.send(Intent::OpenServers);
    offline
        .wait("kept picture on the card", |view| match &view.main {
            MainView::Servers(library) => library
                .unfiled
                .iter()
                .any(|card| card.photo.as_ref().is_some_and(|key| drawable(view, key))),
            _ => false,
        })
        .await;
    offline.shutdown().await;
    bob.shutdown().await;
}

/// The line « Messages privés » of the storage tab.
fn direct_line(view: &AppView) -> Option<String> {
    let figures = admin_view(view)?.storage.as_ref()?.figures.as_ref()?;
    let line = figures
        .lines
        .iter()
        .find(|line| line.label == "Messages privés")?;
    Some(line.value.clone())
}

fn removal(view: &AppView) -> Option<&str> {
    admin_view(view)?
        .removal
        .as_ref()
        .filter(|removal| removal.confirm.is_some())
        .map(|removal| removal.text.as_str())
}

/// Alice writes "salut" to Bob in a direct message.
async fn write_to_bob(alice: &mut Client) {
    alice.send(Intent::Direct(DirectIntent::NewConversation));
    let view = alice
        .wait("bob in the picker", |view| match &view.modal {
            Some(ModalView::MemberPicker(picker)) => {
                picker.rows.iter().any(|row| row.name == "bob")
            }
            _ => false,
        })
        .await;
    let Some(ModalView::MemberPicker(picker)) = &view.modal else {
        panic!("picker expected");
    };
    let bob = picker
        .rows
        .iter()
        .find(|row| row.name == "bob")
        .expect("bob");
    alice.send(Intent::Direct(DirectIntent::Pick(bob.user)));
    alice.send(Intent::Direct(DirectIntent::ConfirmPick));
    alice
        .wait("conversation open", |view| {
            let Some(server) = shown(view) else {
                return false;
            };
            let selected = server
                .direct
                .as_ref()
                .and_then(|direct| direct.rows.iter().find(|row| row.selected));
            view.modal.is_none()
                && selected
                    .is_some_and(|row| server.chat().is_some_and(|chat| chat.id == row.channel))
        })
        .await;
    alice.send(Intent::Edit(Field::Composer, "salut".into()));
    alice.send(Intent::SendDraft);
    alice
        .wait("message sent", |view| {
            shown(view)
                .and_then(|server| server.chat())
                .is_some_and(|chat| chat.messages.iter().any(|m| m.body == "salut"))
        })
        .await;
}

/// F369, F370: the direct messages have their line; their purge is shown
/// before it is confirmed, and a recent message stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_direct_purge_is_shown_then_confirmed() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    redeem(&mut alice, &token.to_hex()).await;
    write_to_bob(&mut alice).await;

    alice.send(Intent::Admin(AdminIntent::Open));
    alice.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Storage)));
    let view = alice
        .wait("figures read", |view| direct_line(view).is_some())
        .await;
    let line = direct_line(&view).expect("line");
    assert!(line.starts_with("1 conversation · 1 message"), "{line}");

    alice.send(Intent::Edit(Field::CleanupDirectDays, "1".into()));
    alice.send(Intent::Storage(StorageIntent::Plan(
        CleanupChoice::DirectOlderThan,
    )));
    let view = alice
        .wait("purge shown", |view| removal(view).is_some())
        .await;
    assert_eq!(
        removal(&view),
        Some("Supprimer les messages privés de plus de 1 jour : rien.")
    );
    alice.send(Intent::Storage(StorageIntent::Confirm));
    let view = alice
        .wait("purge applied", |view| {
            admin_view(view)
                .and_then(|admin| admin.storage.as_ref())
                .is_some_and(|tab| tab.outcome.is_some() && !tab.reading)
        })
        .await;
    let outcome = admin_view(&view).and_then(|admin| admin.storage.clone());
    assert_eq!(
        outcome.and_then(|tab| tab.outcome).as_deref(),
        Some("Supprimé : rien.")
    );
    let line = direct_line(&view).expect("line");
    assert!(line.starts_with("1 conversation · 1 message"), "{line}");
    assert!(matches!(view.main, MainView::Server(_)));

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
