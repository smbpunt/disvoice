//! App model + server manager + real server: jump to
//! an old message, loading in both directions, message received while
//! the thread is detached, return to the latest messages, refused jump
//! (F214, F32, F35).

#![cfg(feature = "audio")]

mod common;

use std::path::Path;
use std::sync::Arc;

use common::{app, free_port, server_with_admins, shown_server, wait};
use disvoice_client_core::app::{AppHandle, AppView, ChatView, Field, HistoryView, Intent};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{ChannelId, HistoryMode, MessageBody, MessageId, Nickname, SettingValue};
use disvoice_server::RunningServer;
use tempfile::TempDir;
use tokio::sync::watch::Receiver;

fn chat(view: &AppView) -> Option<&ChatView> {
    shown_server(view)?.chat()
}

fn focused(view: &AppView) -> Option<String> {
    let chat = chat(view)?;
    let shown = chat.messages.iter().find(|shown| shown.focused)?;
    Some(shown.body.clone())
}

fn last_body(view: &AppView) -> Option<String> {
    Some(chat(view)?.messages.last()?.body.clone())
}

fn unread(view: &AppView) -> Option<String> {
    shown_server(view)?
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.name == "accueil")?
        .unread
        .clone()
}

/// Identifier of the message with this text, read in the history.
async fn find(bob: &mut Connection, channel: ChannelId, text: &str) -> MessageId {
    let mut before = None;
    loop {
        let page = bob
            .fetch_history(channel, before)
            .await
            .expect("historique");
        if let Some(found) = page
            .messages
            .iter()
            .find(|m| m.content.as_text().unwrap().body_text() == text)
        {
            return found.id;
        }
        before = Some(page.next_before().expect("message present"));
    }
}

/// Bob, server admin, wrote 120 messages in "accueil", with the
/// full history.
async fn seeded(port: u16, data: &Path) -> (RunningServer, Connection, TempDir, ChannelId) {
    let bob_dir = tempfile::tempdir().expect("dossier temporaire");
    let (bob_identity, _) = Identity::load_or_create(bob_dir.path()).expect("identity");
    let admins = format!("admins = [\"{}\"]", bob_identity.public_key().to_hex());
    let server = server_with_admins(port, data, &admins).await;
    let mut known = KnownServers::load(bob_dir.path()).expect("serveurs connus");
    let request = ConnectRequest {
        address: ServerAddress::new("127.0.0.1", port).expect("adresse"),
        nickname: Nickname::new("bob").expect("pseudo"),
        password: None,
    };
    let mut bob = connect(&request, &bob_identity, &mut known)
        .await
        .expect("connexion");
    let accueil = bob
        .welcome()
        .server
        .channels
        .iter()
        .find(|channel| channel.name.as_str() == "accueil")
        .expect("canal")
        .id;
    let full = SettingValue::History {
        history: HistoryMode::Full,
    };
    bob.set_channel_setting(accueil, full)
        .await
        .expect("historique complet");
    for index in 0..120 {
        let body = MessageBody::new(format!("ancien {index}")).expect("texte");
        bob.send_message(accueil, body).await.expect("sent");
    }
    (server, bob, bob_dir, accueil)
}

/// Alice adds the server and sees the last 50 messages of "accueil".
async fn alice(dir: &Path, port: u16) -> (AppHandle, Receiver<Arc<AppView>>) {
    let app = app(dir).await;
    let mut views = app.views();
    app.send(Intent::OpenAddServer);
    app.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
    app.send(Intent::Edit(Field::Port, port.to_string()));
    app.send(Intent::Edit(Field::Nickname, "alice".into()));
    app.send(Intent::ConfirmAddServer);
    wait(&mut views, "derniers messages", |view| {
        chat(view).is_some_and(|chat| chat.messages.len() == 50)
    })
    .await;
    (app, views)
}

/// Downwards, page by page, up to the latest messages.
async fn read_down(app: &AppHandle, views: &mut Receiver<Arc<AppView>>) -> Arc<AppView> {
    let mut count = chat(&views.borrow()).map_or(0, |chat| chat.messages.len());
    loop {
        app.send(Intent::LoadNewer);
        let view = wait(views, "page suivante", |view| {
            chat(view).is_some_and(|chat| chat.messages.len() > count)
        })
        .await;
        let shown = chat(&view).expect("chat");
        count = shown.messages.len();
        if shown.newer == HistoryView::Complete {
            return view;
        }
    }
}

#[tokio::test]
async fn a_jump_detaches_the_thread_until_going_back() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let port = free_port();
    let (server, mut bob, _bob_dir, accueil) = seeded(port, data.path()).await;
    let target = find(&mut bob, accueil, "ancien 30").await;
    let doomed = find(&mut bob, accueil, "ancien 10").await;
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let (app, mut views) = alice(dir.path(), port).await;

    // Jump to a message not loaded: the page around it.
    app.send(Intent::JumpToMessage(accueil, target));
    let view = wait(&mut views, "targeted message", |view| {
        focused(view).as_deref() == Some("ancien 30")
    })
    .await;
    let shown = chat(&view).expect("chat");
    assert_eq!(shown.newer, HistoryView::More);
    assert!(shown.back_to_latest);

    // A received message is not added to the detached thread and stays unread.
    let live = MessageBody::new("en direct").expect("texte");
    bob.send_message(accueil, live).await.expect("sent");
    let view = wait(&mut views, "non-lu", |view| {
        unread(view).as_deref() == Some("1")
    })
    .await;
    assert_ne!(last_body(&view).as_deref(), Some("en direct"));

    let view = read_down(&app, &mut views).await;
    assert_eq!(last_body(&view).as_deref(), Some("en direct"));
    assert_eq!(focused(&view).as_deref(), Some("ancien 30"));

    // Return to the latest messages: at the bottom, read, without highlight.
    app.send(Intent::BackToLatest);
    let view = wait(&mut views, "retour en bas", |view| {
        unread(view).is_none() && focused(view).is_none()
    })
    .await;
    assert!(!chat(&view).expect("chat").back_to_latest);

    bob.delete_message(doomed).await.expect("deleted");
    let view = refused_jump(&app, &mut views, accueil, doomed).await;
    assert_eq!(last_body(&view).as_deref(), Some("en direct"));
    assert!(focused(&view).is_none());

    app.shutdown().await;
    server.shutdown().await;
}

/// Jump to a deleted message: refused, the thread stays where it is. The
/// message is still loaded (the window kept the page of the first
/// jump): its deletion must have arrived before the jump.
async fn refused_jump(
    app: &AppHandle,
    views: &mut Receiver<Arc<AppView>>,
    accueil: ChannelId,
    doomed: MessageId,
) -> Arc<AppView> {
    wait(views, "deletion received", |view| {
        chat(view).is_some_and(|chat| chat.messages.iter().all(|shown| shown.id != doomed))
    })
    .await;
    app.send(Intent::JumpToMessage(accueil, doomed));
    wait(views, "jump refused", |view| {
        view.said() == Some("Ce message n'est plus disponible.")
    })
    .await
}
