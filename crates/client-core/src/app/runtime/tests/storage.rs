//! Storage end to end against a real server (F255, F256): the admin reads
//! the figures of the "Storage" tab, a cleanup cancelled removes nothing,
//! a cleanup confirmed says what really left and the figures follow.

use super::admin::{admin_view, redeem};
use super::transfers::{attach, chat, open_accueil, write};
use super::{Client, server};
use crate::app::intent::{AdminIntent, AdminTab, Intent, StorageIntent};
use crate::app::view::{AppView, StorageChannelView};

/// Row of "accueil" in the figures of the tab.
pub(super) fn accueil(view: &AppView) -> Option<&StorageChannelView> {
    admin_view(view)?
        .storage
        .as_ref()?
        .figures
        .as_ref()?
        .channels
        .iter()
        .find(|channel| channel.name == "accueil")
}

pub(super) fn removal_text(view: &AppView) -> Option<&str> {
    admin_view(view)?
        .removal
        .as_ref()
        .filter(|removal| removal.confirm.is_some())
        .map(|removal| removal.text.as_str())
}

/// Two files of 100 bytes posted in "accueil", without text.
pub(super) async fn send_two_files(alice: &mut Client) {
    open_accueil(alice).await;
    let sources = tempfile::tempdir().expect("temporary folder");
    let files = (0..2)
        .map(|index| write(sources.path(), &format!("{index}.bin"), &[index; 100]))
        .collect();
    attach(alice, files).await;
    alice.send(Intent::SendDraft);
    alice
        .wait("files sent", |view| {
            chat(view).is_some_and(|chat| {
                chat.messages
                    .iter()
                    .any(|message| message.attachments.cards.len() == 2)
            })
        })
        .await;
}

/// Shows the files of "accueil" again, confirms, and reads what left.
async fn confirm(alice: &mut Client, remove_files: Intent) {
    alice.send(remove_files);
    alice
        .wait("cleanup shown again", |view| removal_text(view).is_some())
        .await;
    alice.send(Intent::Storage(StorageIntent::Confirm));
    let view = alice
        .wait("cleanup applied", |view| {
            admin_view(view)
                .and_then(|admin| admin.storage.as_ref())
                .is_some_and(|tab| tab.outcome.is_some() && !tab.reading)
                && accueil(view).is_some_and(|row| row.remove_files.is_none())
        })
        .await;
    let tab = admin_view(&view).and_then(|admin| admin.storage.clone());
    assert_eq!(
        tab.and_then(|tab| tab.outcome).as_deref(),
        Some("Supprimé : 1 message, 2 fichiers, 200 o.")
    );
}

/// F255, F256: figures read, then the files of "accueil" shown before
/// leaving; cancelled, nothing leaves; confirmed, what left is said.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn figures_read_then_cleanup_cancelled_then_confirmed() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    send_two_files(&mut alice).await;

    alice.send(Intent::Admin(AdminIntent::Open));
    alice.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Storage)));
    let view = alice
        .wait("figures read", |view| {
            accueil(view).is_some_and(|row| row.detail.contains("2 fichiers"))
        })
        .await;
    let row = accueil(&view).expect("accueil").clone();
    assert_eq!(row.detail, "1 message · 2 fichiers · 200 o");

    let remove_files = row.remove_files.expect("files to remove");
    alice.send(remove_files.clone());
    alice
        .wait("cleanup shown", |view| {
            removal_text(view) == Some("Supprimer les fichiers de #accueil : 1 message, 2 fichiers, 200 o. Les messages avec du texte restent.")
        })
        .await;
    alice.send(Intent::Cancel);
    alice.send(Intent::Storage(StorageIntent::Refresh));
    let view = alice
        .wait("cancelled", |view| {
            admin_view(view).is_some_and(|admin| {
                admin.removal.is_none() && admin.storage.as_ref().is_some_and(|tab| !tab.reading)
            })
        })
        .await;
    assert!(accueil(&view).is_some_and(|row| row.detail.contains("2 fichiers")));

    confirm(&mut alice, remove_files).await;
    alice.shutdown().await;
    server.shutdown().await;
}
