//! Storage settings end to end against a real server (F256, F258, F259):
//! a channel emptied, a shorter retention shown then applied, limits set
//! then read back.

use disvoice_server::RunningServer;

use super::admin::{admin_channel, admin_view, redeem};
use super::storage::{accueil, removal_text, send_two_files};
use super::{Client, channel, server};
use crate::app::intent::{AdminIntent, AdminTab, Field, Intent, StorageIntent};
use crate::app::view::AppView;
use crate::app::{StorageLimitsView, TotalQuotaView};
use disvoice_protocol::Retention;

/// Admin with one message of two files in "accueil", the "Storage" tab
/// open and read.
async fn storage_tab(server: &RunningServer) -> Client {
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    alice.add_server(server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    send_two_files(&mut alice).await;
    alice.send(Intent::Admin(AdminIntent::Open));
    alice.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Storage)));
    alice
        .wait("figures read", |view| accueil(view).is_some())
        .await;
    alice
}

fn limits(view: &AppView) -> Option<&StorageLimitsView> {
    admin_view(view)?.storage.as_ref()?.limits.as_ref()
}

/// F256: "Empty" shows what leaves, pinned included, then empties.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_channel_is_emptied() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = storage_tab(&server).await;
    let empty = accueil(&alice.views.borrow()).and_then(|row| row.empty.clone());
    alice.send(empty.expect("messages to remove"));
    alice
        .wait("emptying shown", |view| {
            removal_text(view)
                == Some("Vider #accueil, épinglés compris : 1 message, 2 fichiers, 200 o.")
        })
        .await;
    alice.send(Intent::Storage(StorageIntent::Confirm));
    let view = alice
        .wait("emptied", |view| {
            accueil(view).is_some_and(|row| row.empty.is_none() && row.remove_files.is_none())
        })
        .await;
    let outcome = admin_view(&view).and_then(|admin| admin.storage.clone()?.outcome);
    assert_eq!(
        outcome.as_deref(),
        Some("Supprimé : 1 message, 2 fichiers, 200 o.")
    );
    alice.shutdown().await;
    server.shutdown().await;
}

/// F258: messages kept 7 days instead of forever: shown (nothing that
/// old here), confirmed, then carried by the channel.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_shorter_retention_is_shown_then_applied() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = storage_tab(&server).await;
    let accueil_id = channel(&alice.views.borrow(), "accueil")
        .expect("accueil")
        .id;
    alice.send(Intent::Storage(StorageIntent::EditRetention(accueil_id)));
    alice.send(Intent::Storage(StorageIntent::KeepMessages(
        Retention::Days7,
    )));
    alice.send(Intent::Storage(StorageIntent::ApplyRetention));
    alice
        .wait("retention shown", |view| {
            removal_text(view).is_some_and(|text| {
                text == "Garder les fichiers toujours et les messages 7 jours dans #accueil supprime tout de suite : rien."
            })
        })
        .await;
    alice.send(Intent::Storage(StorageIntent::Confirm));
    alice
        .wait("retention applied", |view| {
            admin_view(view).is_some_and(|admin| admin.retention.is_none())
                && admin_channel(view, "accueil").is_some_and(|row| {
                    row.retention.label == "Rétention : fichiers toujours, messages 7 jours"
                })
        })
        .await;
    alice.shutdown().await;
    server.shutdown().await;
}

/// F259: limits typed from the current ones, saved, then read back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn limits_are_set_then_read_back() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = storage_tab(&server).await;
    alice
        .wait("limits read", |view| limits(view).is_some())
        .await;
    alice.send(Intent::Edit(Field::StorageMaxFile, "25 Mo".into()));
    alice.send(Intent::Edit(Field::StorageTotalQuota, "5 Go".into()));
    alice.send(Intent::Submit(Field::StorageTotalQuota));
    let view = alice
        .wait("limits read back", |view| {
            let tab = admin_view(view).and_then(|admin| admin.storage.as_ref());
            tab.and_then(|tab| tab.figures.as_ref())
                .is_some_and(|figures| figures.lines.iter().any(|line| line.value == "25 Mo"))
                && tab.is_some_and(|tab| !tab.reading)
        })
        .await;
    let read = limits(&view).expect("limits");
    assert_eq!(read.max_file.text, "25 Mo");
    assert!(
        matches!(&read.total_quota, TotalQuotaView::Typed(field) if field.text == "5 Go"),
        "{:?}",
        read.total_quota
    );
    assert_eq!(read.member_quota.text, "");
    alice.shutdown().await;
    server.shutdown().await;
}
