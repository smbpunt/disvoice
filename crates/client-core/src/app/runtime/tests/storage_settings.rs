//! Storage settings end to end against a real server (F256, F258, F259):
//! a channel emptied, a shorter retention shown then applied, limits set
//! then read back.

use disvoice_server::RunningServer;

use super::admin::{admin_settings, admin_view, open_settings, redeem};
use super::storage::{accueil, removal_text, send_two_files};
use super::{Client, server};
use crate::app::intent::{AdminIntent, AdminTab, Field, Intent, StorageIntent};
use crate::app::view::{AppView, SelectView};
use crate::app::{StorageLimitsView, TotalQuotaView};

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

/// What choosing this value sends.
fn choice(list: &SelectView, label: &str) -> Intent {
    let mut options = list.options.iter();
    let option = options.find(|option| option.label == label);
    option
        .expect("value offered")
        .intent
        .clone()
        .expect("a choice")
}

/// The server keeps the messages of "accueil" so long: the list of its state,
/// not what was just sent.
async fn kept(alice: &mut Client, duration: &str) {
    alice.send(Intent::Admin(AdminIntent::Close));
    alice
        .wait("page closed", |view| admin_view(view).is_none())
        .await;
    alice.send(Intent::Admin(AdminIntent::Open));
    open_settings(alice, "accueil").await;
    alice
        .wait(duration, |view| {
            admin_settings(view, "accueil").is_some_and(|open| open.keep_messages.value == duration)
        })
        .await;
}

/// F258: messages kept 7 days instead of forever: shown (nothing that
/// old here), confirmed, then carried by the channel.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_shorter_retention_is_shown_then_applied() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = storage_tab(&server).await;
    alice.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Channels)));
    let shown = open_settings(&mut alice, "accueil").await;
    alice.send(choice(&shown.keep_messages, "7 jours"));
    let question = |view: &AppView| admin_view(view).and_then(|admin| admin.question.clone());
    let view = alice
        .wait("what it deletes", |view| question(view).is_some())
        .await;
    let asked = question(&view).expect("shown");
    assert_eq!(asked.title, "« accueil » sera gardé moins longtemps");
    let part = &asked.channels[0];
    assert_eq!(part.rows[0].before, "Aujourd'hui : messages toujours");
    assert_eq!(part.rows[0].after, "Ensuite : messages 7 jours");
    assert_eq!(
        part.leaving.as_deref(),
        Some("Rien n'est à supprimer tout de suite.")
    );
    alice.send(asked.confirm.expect("yes"));
    kept(&mut alice, "7 jours").await;
    // Longer: nothing to confirm.
    let shown = open_settings(&mut alice, "accueil").await;
    alice.send(choice(&shown.keep_messages, "90 jours"));
    kept(&mut alice, "90 jours").await;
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
