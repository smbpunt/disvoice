//! App model + server manager + real server: adding a server
//! (F01, F05), paginated history (F32), real-time messages and
//! unreads (F35), fingerprint alert when the certificate changes.

#![cfg(feature = "audio")]

mod common;

use common::{app, free_port, server, server_with_admins, shown_server, wait};
use disvoice_client_core::app::{
    AppHandle, AppView, ConnectionBadge, Field, HistoryView, Intent, ModalView,
};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, SERVER_LIST_FILE, ServerAddress,
    ServerList, connect,
};
use disvoice_protocol::{ChannelId, HistoryMode, MessageBody, Nickname, SettingValue};
use tempfile::TempDir;

fn history(view: &AppView) -> Option<(usize, HistoryView)> {
    let chat = shown_server(view)?.chat()?;
    Some((chat.messages.len(), chat.history))
}

/// Adds the server through the form, like the user.
fn add_server(app: &AppHandle, port: u16, nickname: &str) {
    app.send(Intent::OpenAddServer);
    app.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
    app.send(Intent::Edit(Field::Port, port.to_string()));
    app.send(Intent::Edit(Field::Nickname, nickname.into()));
    app.send(Intent::ConfirmAddServer);
}

/// Identity of another user, in their own folder.
fn other_identity() -> (Identity, TempDir) {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let (identity, _) = Identity::load_or_create(dir.path()).expect("identity");
    (identity, dir)
}

/// Another user, connected directly.
async fn other_user(port: u16, nickname: &str, user: (Identity, TempDir)) -> (Connection, TempDir) {
    let (identity, dir) = user;
    let mut known = KnownServers::load(dir.path()).expect("serveurs connus");
    let request = ConnectRequest {
        address: ServerAddress::new("127.0.0.1", port).expect("adresse"),
        nickname: Nickname::new(nickname).expect("pseudo"),
        password: None,
    };
    let connection = connect(&request, &identity, &mut known)
        .await
        .expect("connexion");
    (connection, dir)
}

fn channel_named(connection: &Connection, name: &str) -> ChannelId {
    let channels = &connection.welcome().server.channels;
    channels
        .iter()
        .find(|channel| channel.name.as_str() == name)
        .expect("canal connu")
        .id
}

async fn say(connection: &mut Connection, channel: ChannelId, text: &str) {
    let body = MessageBody::new(text).expect("valid message");
    connection
        .send_message(channel, body)
        .await
        .expect("message sent");
}

fn unread(view: &AppView, channel: &str) -> Option<String> {
    shown_server(view)?
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.name == channel)?
        .unread
        .clone()
}

#[tokio::test]
async fn added_server_shows_paginated_history_live_messages_and_unread() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let port = free_port();
    let bob_identity = other_identity();
    let admins = format!("admins = [\"{}\"]", bob_identity.0.public_key().to_hex());
    let server = server_with_admins(port, data.path(), &admins).await;
    let (mut bob, _bob_dir) = other_user(port, "bob", bob_identity).await;
    let accueil = channel_named(&bob, "accueil");
    let discussion = channel_named(&bob, "discussion");
    // Full history (F53): alice, who arrived later, reads the old messages.
    let full = SettingValue::History {
        history: HistoryMode::Full,
    };
    bob.set_channel_setting(accueil, full)
        .await
        .expect("historique complet");
    for index in 0..120 {
        say(&mut bob, accueil, &format!("ancien {index}")).await;
    }

    let dir = tempfile::tempdir().expect("dossier temporaire");
    let app = app(dir.path()).await;
    let mut views = app.views();
    add_server(&app, port, "alice");
    let view = wait(&mut views, "first page", |view| {
        view.modal.is_none() && history(view) == Some((50, HistoryView::More))
    })
    .await;
    assert_eq!(view.servers[0].name, "Chez nous");
    let saved = ServerList::load(dir.path()).expect("saved list");
    assert_eq!(saved.iter().count(), 1);
    assert!(dir.path().join(SERVER_LIST_FILE).exists());

    app.send(Intent::LoadOlder);
    wait(&mut views, "second page", |view| {
        history(view) == Some((100, HistoryView::More))
    })
    .await;
    app.send(Intent::LoadOlder);
    let view = wait(&mut views, "start of the channel", |view| {
        history(view) == Some((120, HistoryView::Complete))
    })
    .await;
    let first = &shown_server(&view)
        .expect("serveur")
        .chat()
        .expect("chat")
        .messages[0];
    assert_eq!(
        (first.author.as_str(), first.body.as_str()),
        ("bob", "ancien 0")
    );

    // Other channel: unread, on the channel and the server (F35).
    say(&mut bob, discussion, "tu es là ?").await;
    let view = wait(&mut views, "non-lu", |view| {
        unread(view, "discussion").as_deref() == Some("1")
    })
    .await;
    assert_eq!(view.servers[0].unread.as_deref(), Some("1"));
    // Displayed channel: the message arrives in real time and stays read.
    say(&mut bob, accueil, "en direct").await;
    let view = wait(&mut views, "message en direct", |view| {
        history(view).is_some_and(|(count, _)| count == 121)
    })
    .await;
    assert_eq!(unread(&view, "accueil"), None);
    // Opening the channel marks it read.
    let discussion_id = shown_server(&view)
        .expect("serveur")
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.name == "discussion")
        .expect("canal")
        .id;
    app.send(Intent::SelectChannel(discussion_id));
    wait(&mut views, "canal lu", |view| {
        view.servers[0].unread.is_none() && history(view).is_some_and(|(count, _)| count == 1)
    })
    .await;

    app.shutdown().await;
    server.shutdown().await;
}

#[tokio::test]
async fn changed_certificate_raises_the_alert_then_trust_reconnects() {
    let port = free_port();
    let first_data = tempfile::tempdir().expect("dossier temporaire");
    let first = server(port, first_data.path()).await;
    let old = first.certificate_fingerprint().to_owned();
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let app = app(dir.path()).await;
    let mut views = app.views();
    add_server(&app, port, "alice");
    wait(&mut views, "server added", |view| {
        shown_server(view).is_some()
    })
    .await;
    first.shutdown().await;

    // Same address, other certificate.
    let second_data = tempfile::tempdir().expect("dossier temporaire");
    let impostor = server(port, second_data.path()).await;
    let new = impostor.certificate_fingerprint().to_owned();
    let view = wait(&mut views, "fingerprint alert", |view| {
        matches!(view.modal, Some(ModalView::Fingerprint(_)))
    })
    .await;
    let Some(ModalView::Fingerprint(alert)) = &view.modal else {
        unreachable!("alert checked by the wait");
    };
    assert_eq!((&alert.expected, &alert.presented), (&old, &new));

    app.send(Intent::TrustCertificate);
    wait(&mut views, "reconnected with the new certificate", |view| {
        view.modal.is_none() && view.servers[0].badge == ConnectionBadge::Online
    })
    .await;
    // The fingerprint is written in the background, at the latest on quitting.
    app.shutdown().await;
    let known = KnownServers::load(dir.path()).expect("serveurs connus");
    let address = ServerAddress::new("127.0.0.1", port).expect("adresse");
    assert_eq!(known.pinned(&address).map(|pin| pin.to_string()), Some(new));

    impostor.shutdown().await;
}
