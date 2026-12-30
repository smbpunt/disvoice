//! Direct messages between two headless clients and a real server
//! (F315, F322 to F324, F378): alice opens the conversation from bob's
//! card and writes, bob sees it in his list and answers; bob offline
//! finds alice's messages unread when he comes back.

#![cfg(feature = "audio")]

mod common;

use std::sync::Arc;

use common::{app, free_port, server, shown_server, wait};
use disvoice_client_core::app::{
    AppHandle, AppView, CardAnchor, ChatKindView, Field, HomeFigure, HomePage, Intent, MainView,
    MemberCardIntent, ModalView,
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

/// Types `text` in the composer and sends it.
fn write(app: &AppHandle, text: &str) {
    app.send(Intent::Edit(Field::Composer, text.into()));
    app.send(Intent::SendDraft);
}

/// The row of the conversation named `name`: its unread badge.
fn row_unread(view: &AppView, name: &str) -> Option<Option<String>> {
    let row = shown_server(view)?
        .direct
        .as_ref()?
        .rows
        .iter()
        .find(|row| row.name == name)?;
    Some(row.unread.clone())
}

/// Bodies of the displayed conversation, titled `title`.
fn conversation(view: &AppView, title: &str) -> Option<Vec<String>> {
    let chat = shown_server(view)?.chat()?;
    (chat.kind == ChatKindView::Direct && chat.title.text == title).then(|| {
        chat.messages
            .iter()
            .map(|message| message.body.clone())
            .collect()
    })
}

/// Value of a figure of the busy home.
fn figure(view: &AppView, wanted: HomeFigure) -> Option<u64> {
    let MainView::Home(home) = &view.main else {
        return None;
    };
    let HomePage::Busy(busy) = &home.page else {
        return None;
    };
    busy.figures
        .iter()
        .find(|figure| figure.figure == wanted)
        .map(|figure| figure.value)
}

/// Alice opens bob's card and its "Send a direct message".
async fn alice_opens_bob(alice: &AppHandle) {
    let mut views = alice.views();
    let view = wait(&mut views, "bob online", |view| {
        shown_server(view).is_some_and(|server| {
            server
                .members
                .members
                .iter()
                .any(|member| member.name == "bob")
        })
    })
    .await;
    let bob = shown_server(&view)
        .and_then(|server| {
            server
                .members
                .members
                .iter()
                .find(|member| member.name == "bob")
        })
        .map(|member| member.card)
        .expect("bob in the column");
    let anchor = CardAnchor::new(400, 300, 1440, 900);
    alice.send(Intent::MemberCard(MemberCardIntent::Open(bob, anchor)));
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
        view.modal.is_none() && conversation(view, "bob").is_some()
    })
    .await;
}

/// Bob opens the conversation of his list, reads it and answers.
async fn bob_answers(bob: &AppHandle, views: &mut watch::Receiver<Arc<AppView>>) {
    let channel = shown_server(&views.borrow())
        .and_then(|server| server.direct.as_ref()?.rows.first().map(|row| row.channel))
        .expect("row");
    bob.send(Intent::SelectChannel(channel));
    wait(views, "read by bob", |view| {
        conversation(view, "alice").is_some_and(|bodies| bodies == ["salut bob"])
            && row_unread(view, "alice") == Some(None)
    })
    .await;
    write(bob, "coucou alice");
}

#[tokio::test]
async fn two_clients_write_to_each_other_and_find_their_unread() {
    let data = tempfile::tempdir().expect("temporary folder");
    let port = free_port();
    let server = server(port, data.path()).await;
    let alice_dir = tempfile::tempdir().expect("temporary folder");
    let bob_dir = tempfile::tempdir().expect("temporary folder");
    let alice = app(alice_dir.path()).await;
    let bob = app(bob_dir.path()).await;
    add_server(&bob, port, "bob");
    let mut bob_views = bob.views();
    wait(&mut bob_views, "bob connected", |view| {
        shown_server(view).is_some_and(|server| {
            server
                .direct
                .as_ref()
                .is_some_and(|direct| direct.empty.is_some())
        })
    })
    .await;
    add_server(&alice, port, "alice");
    alice_opens_bob(&alice).await;

    // Alice writes: the conversation appears in bob's list, unread.
    write(&alice, "salut bob");
    wait(&mut bob_views, "alice in bob's list", |view| {
        row_unread(view, "alice") == Some(Some("1".to_owned()))
    })
    .await;
    bob_answers(&bob, &mut bob_views).await;
    let mut alice_views = alice.views();
    wait(&mut alice_views, "the answer", |view| {
        conversation(view, "bob").is_some_and(|bodies| bodies == ["salut bob", "coucou alice"])
    })
    .await;

    // Bob leaves; alice writes twice; bob comes back to his unread.
    bob.shutdown().await;
    write(&alice, "tu es là ?");
    write(&alice, "je t'attends");
    wait(&mut alice_views, "both sent", |view| {
        conversation(view, "bob").is_some_and(|bodies| bodies.len() == 4)
    })
    .await;
    let bob = app(bob_dir.path()).await;
    let mut bob_views = bob.views();
    let view = wait(&mut bob_views, "unread direct messages at home", |view| {
        figure(view, HomeFigure::DirectMessages) == Some(2)
    })
    .await;
    // A direct message is not a mention of my name in the figures.
    assert_eq!(figure(&view, HomeFigure::PersonalMentions), Some(0));

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
