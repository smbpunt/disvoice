//! "Amis en ligne" and the profile saved on leaving a field, between
//! headless clients and a real server (F372, F373, F375, F376): alice
//! writes more to carl than to bob; back, her home lists carl before bob
//! from the counts of `welcome`, and a click opens our conversation; bob
//! renames himself by leaving the field, and alice's home follows.

#![cfg(feature = "audio")]

mod common;

use std::sync::Arc;

use common::{app, free_port, server, shown_server, wait};
use disvoice_client_core::app::{
    AppHandle, AppView, CardAnchor, ChatKindView, Field, FriendsView, Intent, MainView,
    MemberCardIntent, ModalView, MyProfileView, SettingsTab, SettingsView,
};
use tokio::sync::watch;

/// Adds the server through the form, like the user.
fn add_server(app: &AppHandle, port: u16, nickname: &str) {
    app.send(Intent::OpenAddServer);
    app.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
    app.send(Intent::Edit(Field::Port, port.to_string()));
    app.send(Intent::Edit(Field::Nickname, nickname.into()));
    app.send(Intent::ConfirmAddServer);
}

/// The displayed direct message, titled `title`: its message count.
fn conversation(view: &AppView, title: &str) -> Option<usize> {
    let chat = shown_server(view)?.chat()?;
    (chat.kind == ChatKindView::Direct && chat.title.text == title).then_some(chat.messages.len())
}

/// "Amis en ligne" of the home.
fn friends(view: &AppView) -> Option<&FriendsView> {
    match &view.main {
        MainView::Home(home) => home.friends.as_ref(),
        _ => None,
    }
}

/// Names listed for the first server.
fn names(view: &AppView) -> Vec<String> {
    friends(view)
        .and_then(|friends| friends.servers.first())
        .map(|server| {
            server
                .friends
                .iter()
                .map(|friend| friend.name.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// The "Profile" tab shows my profile, read.
fn profile_read(view: &AppView) -> bool {
    let Some(ModalView::Settings(settings)) = &view.modal else {
        return false;
    };
    matches!(settings.as_ref(), SettingsView::Profile(profile)
        if profile.mine.as_ref().and_then(MyProfileView::parts).is_some())
}

/// Waits for a connected server with `others` other members online.
async fn connected(views: &mut watch::Receiver<Arc<AppView>>, others: usize) {
    wait(views, "the others online", |view| {
        shown_server(view).is_some_and(|server| server.members.members.len() == others + 1)
    })
    .await;
}

/// Alice opens `name`'s card, its "Send a direct message", then writes
/// `count` messages.
async fn alice_writes(alice: &AppHandle, name: &str, count: usize) {
    let mut views = alice.views();
    alice.send(Intent::OpenHome);
    let view = wait(&mut views, "listed at home", |view| {
        names(view).iter().any(|listed| listed == name)
    })
    .await;
    let target = friends(&view)
        .and_then(|friends| friends.servers.first())
        .and_then(|server| server.friends.iter().find(|friend| friend.name == name))
        .map(|friend| friend.target)
        .expect("listed");
    let anchor = CardAnchor::new(400, 300, 1440, 900);
    alice.send(Intent::MemberCard(MemberCardIntent::Open(target, anchor)));
    let view = wait(
        &mut views,
        "card with its button",
        |view| matches!(&view.modal, Some(ModalView::MemberCard(card)) if card.direct.is_some()),
    )
    .await;
    let Some(ModalView::MemberCard(card)) = &view.modal else {
        unreachable!("waited for");
    };
    let button = card.direct.clone().expect("button");
    alice.send(button.intent.expect("available"));
    wait(&mut views, "our conversation shown", |view| {
        view.modal.is_none() && conversation(view, name) == Some(0)
    })
    .await;
    for n in 1..=count {
        alice.send(Intent::Edit(Field::Composer, format!("message {n}")));
        alice.send(Intent::SendDraft);
        wait(&mut views, "message sent", |view| {
            conversation(view, name) == Some(n)
        })
        .await;
    }
}

#[tokio::test]
async fn online_friends_follow_our_messages_and_the_saved_nickname() {
    let data = tempfile::tempdir().expect("temporary folder");
    let port = free_port();
    let server = server(port, data.path()).await;
    let dirs: Vec<_> = (0..3)
        .map(|_| tempfile::tempdir().expect("temporary folder"))
        .collect();
    let bob = app(dirs[1].path()).await;
    let carl = app(dirs[2].path()).await;
    add_server(&bob, port, "bob");
    connected(&mut bob.views(), 0).await;
    add_server(&carl, port, "carl");
    connected(&mut carl.views(), 1).await;
    let alice = app(dirs[0].path()).await;
    add_server(&alice, port, "alice");
    connected(&mut alice.views(), 2).await;
    alice_writes(&alice, "bob", 1).await;
    alice_writes(&alice, "carl", 2).await;
    alice.shutdown().await;

    // Back, on the home: the counts come with `welcome` (F373).
    let alice = app(dirs[0].path()).await;
    let mut views = alice.views();
    let view = wait(&mut views, "carl then bob", |view| {
        names(view) == ["carl", "bob"]
    })
    .await;
    let carl_row = friends(&view).expect("section").servers[0].friends[0].clone();
    alice.send(carl_row.open(CardAnchor::new(400, 300, 1440, 900)));
    wait(&mut views, "our conversation with carl", |view| {
        view.modal.is_none() && conversation(view, "carl") == Some(2)
    })
    .await;

    // Bob renames himself by leaving the field (F376).
    bob.send(Intent::OpenSettings);
    bob.send(Intent::ShowSettingsTab(SettingsTab::Profile));
    wait(&mut bob.views(), "bob's profile read", profile_read).await;
    bob.send(Intent::Edit(Field::ProfileNickname, "bobby".into()));
    bob.send(Intent::FieldLeft(Field::ProfileNickname));
    alice.send(Intent::OpenHome);
    wait(&mut views, "bob renamed at alice's", |view| {
        names(view) == ["carl", "bobby"]
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    carl.shutdown().await;
    server.shutdown().await;
}
