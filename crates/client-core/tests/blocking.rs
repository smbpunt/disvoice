//! Blocking and direct messages switched off, between headless clients
//! and a real server (F335, F336, F340, F378): bob blocks alice from her
//! card, alice's next message is refused with « MP impossible. », bob's
//! composer says he blocked her; unblocked, her messages pass again. Then
//! the admin switches direct messages off in the file: alice's section
//! and displayed conversation go at once.

#![cfg(feature = "audio")]

mod common;

use std::sync::Arc;

use common::{
    admin_connection, app, free_port, server_with_admins, shown_server, switch_direct_off, wait,
};
use disvoice_client_core::Identity;
use disvoice_client_core::app::{
    AppHandle, AppView, CardAnchor, ChatKindView, Field, Intent, MemberCardIntent, MemberCardView,
    ModalView,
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

/// Bodies of the displayed conversation, titled `title`.
fn conversation(view: &AppView, title: &str) -> Option<Vec<String>> {
    let chat = shown_server(view)?.chat()?;
    (chat.kind == ChatKindView::Direct && chat.title == title).then(|| {
        chat.messages
            .iter()
            .map(|message| message.body.clone())
            .collect()
    })
}

/// Opens the card of `name`, seen online in the column, and returns it
/// once its profile is read.
async fn card_of(
    app: &AppHandle,
    views: &mut watch::Receiver<Arc<AppView>>,
    name: &str,
) -> MemberCardView {
    let view = wait(views, "the member online", |view| {
        shown_server(view)
            .is_some_and(|server| server.members.members.iter().any(|m| m.name == name))
    })
    .await;
    let target = shown_server(&view)
        .and_then(|server| server.members.members.iter().find(|m| m.name == name))
        .map(|member| member.card)
        .expect("in the column");
    let anchor = CardAnchor::new(400, 300, 1440, 900);
    app.send(Intent::MemberCard(MemberCardIntent::Open(target, anchor)));
    let view = wait(views, "the card read", |view| {
        matches!(&view.modal, Some(ModalView::MemberCard(card))
            if card.direct.is_some() && card.loading.is_none())
    })
    .await;
    match &view.modal {
        Some(ModalView::MemberCard(card)) => (**card).clone(),
        _ => unreachable!("waited for"),
    }
}

/// Alice opens bob's card and its "Send a direct message", then writes.
async fn alice_writes_to_bob(alice: &AppHandle) {
    let mut views = alice.views();
    let card = card_of(alice, &mut views, "bob").await;
    let open = card
        .direct
        .and_then(|direct| direct.intent)
        .expect("active");
    alice.send(open);
    wait(&mut views, "our conversation", |view| {
        conversation(view, "bob").is_some()
    })
    .await;
    write(alice, "salut bob");
    wait(&mut views, "sent", |view| {
        conversation(view, "bob").is_some_and(|bodies| bodies == ["salut bob"])
    })
    .await;
}

/// Bob blocks alice from her card: « Débloquer » once the server agrees.
async fn bob_blocks_alice(bob: &AppHandle) {
    let mut views = bob.views();
    let card = card_of(bob, &mut views, "alice").await;
    let block = card.block.expect("Bloquer");
    assert_eq!(block.label, "Bloquer");
    bob.send(block.intent);
    wait(&mut views, "blocked", |view| {
        matches!(&view.modal, Some(ModalView::MemberCard(card))
            if card.block.as_ref().is_some_and(|button| button.label == "Débloquer"))
    })
    .await;
    bob.send(Intent::MemberCard(MemberCardIntent::Close));
}

#[tokio::test]
async fn a_block_refuses_then_unblocking_lets_through_then_direct_messages_switch_off() {
    let data = tempfile::tempdir().expect("temporary folder");
    let root_dir = tempfile::tempdir().expect("temporary folder");
    let (root, _) = Identity::load_or_create(root_dir.path()).expect("identity");
    let port = free_port();
    let admins = format!("admins = [\"{}\"]", root.public_key().to_hex());
    let server = server_with_admins(port, data.path(), &admins).await;
    let alice_dir = tempfile::tempdir().expect("temporary folder");
    let bob_dir = tempfile::tempdir().expect("temporary folder");
    let bob = app(bob_dir.path()).await;
    add_server(&bob, port, "bob");
    let alice = app(alice_dir.path()).await;
    add_server(&alice, port, "alice");
    alice_writes_to_bob(&alice).await;
    bob_blocks_alice(&bob).await;

    // Alice's next message is refused, without any other detail.
    let mut alice_views = alice.views();
    write(&alice, "tu es là ?");
    wait(&mut alice_views, "refused", |view| {
        view.notice.as_deref() == Some("MP impossible.")
    })
    .await;

    bob_unblocks_from_the_composer(&bob).await;
    let mut bob_views = bob.views();
    write(&alice, "et maintenant ?");
    wait(&mut bob_views, "her message passes", |view| {
        conversation(view, "alice")
            .is_some_and(|bodies| bodies.last().is_some_and(|last| last == "et maintenant ?"))
    })
    .await;

    // Switched off live: alice's section and conversation go at once.
    let mut admin = admin_connection(root_dir.path(), &root, port).await;
    switch_direct_off(&mut admin, "enabled").await;
    wait(&mut alice_views, "no more direct messages", |view| {
        shown_server(view).is_some_and(|server| {
            server.direct.is_none()
                && server
                    .chat()
                    .is_some_and(|chat| chat.kind != ChatKindView::Direct)
        })
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Bob's composer says he blocked alice; « Débloquer » brings it back.
async fn bob_unblocks_from_the_composer(bob: &AppHandle) {
    let mut bob_views = bob.views();
    let channel = shown_server(&bob_views.borrow())
        .and_then(|server| server.direct.as_ref()?.rows.first().map(|row| row.channel))
        .expect("alice's row");
    bob.send(Intent::SelectChannel(channel));
    let view = wait(&mut bob_views, "composer replaced", |view| {
        shown_server(view)
            .and_then(|server| server.chat())
            .and_then(|chat| chat.closed.as_ref())
            .is_some_and(|closed| closed.text == "Vous avez bloqué alice.")
    })
    .await;
    let unblock = shown_server(&view)
        .and_then(|server| server.chat()?.closed.clone()?.unblock)
        .expect("Débloquer");
    bob.send(unblock.intent);
    wait(&mut bob_views, "composer back", |view| {
        shown_server(view)
            .and_then(|server| server.chat())
            .is_some_and(|chat| chat.closed.is_none())
    })
    .await;
}
