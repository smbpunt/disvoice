//! A group between three headless clients and a real server (F318 to
//! F320, F328): alice creates it with the member picker and writes, bob
//! reads it and alice sees « Vu par bob », bob leaves and alice reads the
//! line that says so.

#![cfg(feature = "audio")]

mod common;

use common::{app, free_port, server, shown_server, wait};
use disvoice_client_core::app::{
    AppHandle, AppView, ChatKindView, DirectIntent, Field, Intent, MessageView, ModalView,
};

/// Adds the server through the form, like the user.
fn add_server(app: &AppHandle, port: u16, nickname: &str) {
    app.send(Intent::OpenAddServer);
    app.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
    app.send(Intent::Edit(Field::Port, port.to_string()));
    app.send(Intent::Edit(Field::Nickname, nickname.into()));
    app.send(Intent::ConfirmAddServer);
}

/// Connected, with the others online in the column.
async fn connected(app: &AppHandle, others: &[&str]) {
    let mut views = app.views();
    wait(&mut views, "the others online", |view| {
        shown_server(view).is_some_and(|server| {
            server
                .direct
                .as_ref()
                .is_some_and(|direct| direct.empty.is_some())
                && others.iter().all(|other| {
                    server
                        .members
                        .members
                        .iter()
                        .any(|member| member.name == *other)
                })
        })
    })
    .await;
}

/// The messages of the displayed group, titled `title`.
fn group(view: &AppView, title: &str) -> Option<Vec<MessageView>> {
    let chat = shown_server(view)?.chat()?;
    (chat.kind == ChatKindView::Direct && chat.title.text == title).then(|| chat.messages.to_vec())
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
    wait(&mut views, "the group shown", |view| {
        view.modal.is_none() && group(view, "bob, carl").is_some()
    })
    .await;
}

#[tokio::test]
async fn three_clients_create_a_group_read_it_and_leave_it() {
    let data = tempfile::tempdir().expect("temporary folder");
    let port = free_port();
    let server = server(port, data.path()).await;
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
    alice.send(Intent::Edit(Field::Composer, "salut vous deux".into()));
    alice.send(Intent::SendDraft);

    // Bob finds the group in his list, named by the others (in the
    // server's order: they all came at once), and reads it.
    let mut bob_views = bob.views();
    let view = wait(&mut bob_views, "the group in bob's list", |view| {
        shown_server(view).is_some_and(|server| {
            server
                .direct
                .iter()
                .flat_map(|direct| &direct.rows)
                .any(|row| {
                    (row.name == "alice, carl" || row.name == "carl, alice") && row.unread.is_some()
                })
        })
    })
    .await;
    let row = shown_server(&view)
        .and_then(|server| server.direct.as_ref()?.rows.first())
        .expect("row");
    let (channel, title) = (row.channel, row.name.clone());
    bob.send(Intent::SelectChannel(channel));
    wait(&mut bob_views, "read by bob", |view| {
        group(view, &title).is_some_and(|messages| messages.len() == 1)
    })
    .await;

    // Alice sees who read her message.
    let mut alice_views = alice.views();
    wait(&mut alice_views, "Vu par bob", |view| {
        group(view, "bob, carl").is_some_and(|messages| {
            messages.last().and_then(|message| message.seen.as_deref()) == Some("Vu par bob")
        })
    })
    .await;

    // Bob leaves, after the question.
    bob.send(Intent::Direct(DirectIntent::Leave(channel)));
    wait(&mut bob_views, "the question", |view| {
        matches!(view.modal, Some(ModalView::LeaveGroup(_)))
    })
    .await;
    bob.send(Intent::Direct(DirectIntent::ConfirmLeave));
    wait(&mut bob_views, "the group gone for bob", |view| {
        shown_server(view).is_some_and(|server| {
            server
                .direct
                .as_ref()
                .is_some_and(|direct| direct.rows.is_empty())
                && server.chat().is_none_or(|chat| chat.id != channel)
        })
    })
    .await;
    wait(&mut alice_views, "the line for alice", |view| {
        group(view, "carl").is_some_and(|messages| {
            messages
                .last()
                .is_some_and(|message| message.notices == ["bob a quitté le groupe."])
        })
    })
    .await;

    for app in [alice, bob, carl] {
        app.shutdown().await;
    }
    server.shutdown().await;
}
