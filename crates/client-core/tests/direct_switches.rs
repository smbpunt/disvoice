//! Direct messages refused by a member, and groups switched off alone,
//! between headless clients and a real server (F339, F340): bob checks
//! « Refuser les messages privés », alice finds his card greyed with the
//! reason; the admin switches groups off, alice's group goes and her
//! direct messages stay.

#![cfg(feature = "audio")]

mod common;

use common::{
    admin_connection, app, free_port, server_with_admins, shown_server, switch_direct_off, wait,
};
use disvoice_client_core::Identity;

use disvoice_client_core::app::{
    AppHandle, AppView, CardAnchor, DirectIntent, DirectPartView, Field, Intent, MemberCardIntent,
    ModalView, SettingsTab, SettingsView,
};

/// Adds the server through the form, like the user.
fn add_server(app: &AppHandle, port: u16, nickname: &str) {
    app.send(Intent::OpenAddServer);
    app.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
    app.send(Intent::Edit(Field::Port, port.to_string()));
    app.send(Intent::Edit(Field::Nickname, nickname.into()));
    app.send(Intent::ConfirmAddServer);
}

/// Connected, with these members seen online.
async fn connected(app: &AppHandle, others: &[&str]) {
    let mut views = app.views();
    wait(&mut views, "connected with the others", |view| {
        shown_server(view).is_some_and(|server| {
            others
                .iter()
                .all(|name| server.members.members.iter().any(|m| m.name == *name))
        })
    })
    .await;
}

/// My direct messages part of the "Profile" tab, once read.
fn direct_part(view: &AppView) -> Option<&DirectPartView> {
    let Some(ModalView::Settings(settings)) = &view.modal else {
        return None;
    };
    let SettingsView::Profile(profile) = &**settings else {
        return None;
    };
    profile.mine.as_ref()?.direct.as_ref()
}

/// Bob checks « Refuser les messages privés » in his "Profile" tab.
async fn bob_refuses(bob: &AppHandle) {
    let mut views = bob.views();
    bob.send(Intent::OpenSettings);
    bob.send(Intent::ShowSettingsTab(SettingsTab::Profile));
    let view = wait(&mut views, "the box", |view| {
        direct_part(view).is_some_and(|part| part.refuse.toggle.is_some())
    })
    .await;
    let toggle = direct_part(&view).and_then(|part| part.refuse.toggle.clone());
    bob.send(toggle.expect("tickable"));
    wait(&mut views, "checked by the server", |view| {
        direct_part(view).is_some_and(|part| part.refuse.on && part.refuse.toggle.is_some())
    })
    .await;
    bob.send(Intent::Cancel);
}

#[tokio::test]
async fn a_member_who_refuses_has_a_greyed_card() {
    let data = tempfile::tempdir().expect("temporary folder");
    let port = free_port();
    let server = server_with_admins(port, data.path(), "").await;
    let dirs: Vec<_> = (0..2)
        .map(|_| tempfile::tempdir().expect("temporary folder"))
        .collect();
    let bob = app(dirs[1].path()).await;
    add_server(&bob, port, "bob");
    connected(&bob, &[]).await;
    bob_refuses(&bob).await;
    let alice = app(dirs[0].path()).await;
    add_server(&alice, port, "alice");
    connected(&alice, &["bob"]).await;

    let mut views = alice.views();
    let target = shown_server(&views.borrow())
        .and_then(|server| server.members.members.iter().find(|m| m.name == "bob"))
        .map(|member| member.card)
        .expect("in the column");
    let anchor = CardAnchor::new(400, 300, 1440, 900);
    alice.send(Intent::MemberCard(MemberCardIntent::Open(target, anchor)));
    wait(&mut views, "the card greyed", |view| {
        matches!(&view.modal, Some(ModalView::MemberCard(card))
        if card.loading.is_none() && card.direct.as_ref().is_some_and(|direct| {
            direct.intent.is_none()
                && direct.why.as_deref() == Some("bob n'accepte pas les messages privés.")
        }))
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Alice ticks bob and carl in the picker of "+" and creates the group.
async fn alice_creates_the_group(alice: &AppHandle) {
    let mut views = alice.views();
    alice.send(Intent::Direct(DirectIntent::NewConversation));
    let view = wait(&mut views, "the picker", |view| {
        matches!(&view.modal, Some(ModalView::MemberPicker(picker)) if picker.rows.len() == 2)
    })
    .await;
    let Some(ModalView::MemberPicker(picker)) = &view.modal else {
        unreachable!("waited for");
    };
    for row in &picker.rows {
        alice.send(row.action.clone().expect("tickable"));
    }
    let view = wait(&mut views, "both ticked", |view| {
        matches!(&view.modal, Some(ModalView::MemberPicker(picker)) if picker.confirm.is_some()
            && picker.rows.iter().all(|row| row.ticked))
    })
    .await;
    let Some(ModalView::MemberPicker(picker)) = &view.modal else {
        unreachable!("waited for");
    };
    let (_, create) = picker.confirm.clone().expect("Créer le groupe");
    alice.send(create);
    wait(&mut views, "the group listed", |view| {
        view.modal.is_none() && rows(view).iter().any(|name| name == "bob, carl")
    })
    .await;
}

/// Names of the rows of my direct messages.
fn rows(view: &AppView) -> Vec<String> {
    shown_server(view)
        .and_then(|server| server.direct.as_ref())
        .map(|direct| direct.rows.iter().map(|row| row.name.clone()).collect())
        .unwrap_or_default()
}

#[tokio::test]
async fn switching_groups_off_alone_keeps_direct_messages() {
    let data = tempfile::tempdir().expect("temporary folder");
    let root_dir = tempfile::tempdir().expect("temporary folder");
    let (root, _) = Identity::load_or_create(root_dir.path()).expect("identity");
    let port = free_port();
    let admins = format!("admins = [\"{}\"]", root.public_key().to_hex());
    let server = server_with_admins(port, data.path(), &admins).await;
    let dirs: Vec<_> = (0..3)
        .map(|_| tempfile::tempdir().expect("temporary folder"))
        .collect();
    let bob = app(dirs[1].path()).await;
    let carl = app(dirs[2].path()).await;
    // Bob registers first: the group is named in the order of the accounts.
    add_server(&bob, port, "bob");
    connected(&bob, &[]).await;
    add_server(&carl, port, "carl");
    connected(&carl, &[]).await;
    let alice = app(dirs[0].path()).await;
    add_server(&alice, port, "alice");
    connected(&alice, &["bob", "carl"]).await;
    alice_creates_the_group(&alice).await;

    let mut admin = admin_connection(root_dir.path(), &root, port).await;
    switch_direct_off(&mut admin, "groups").await;
    let mut views = alice.views();
    wait(&mut views, "the group gone, the section kept", |view| {
        shown_server(view).is_some_and(|server| server.direct.is_some())
            && rows(view).iter().all(|name| name != "bob, carl")
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    carl.shutdown().await;
    server.shutdown().await;
}
