//! Modèle d'application + gestionnaire de serveurs + vrai serveur : ajout
//! d'un serveur (F01, F05), historique paginé (F32), messages en temps réel
//! et non-lus (F35), alerte d'empreinte quand le certificat change.

#![cfg(feature = "audio")]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use disvoice_client_core::app::{
    AppConfig, AppHandle, AppView, Field, HistoryView, Intent, MainView, ModalView, ServerView,
    TimeZoneChoice, launch,
};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ManagerOptions, ReconnectPolicy,
    SERVER_LIST_FILE, ServerAddress, ServerList, connect,
};
use disvoice_protocol::{ChannelId, HistoryMode, MessageBody, Nickname};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use tempfile::TempDir;
use tokio::sync::watch;

const WAIT: Duration = Duration::from_secs(30);

/// Canal texte hors catégorie, puis « Général » (texte et vocal) ; `admins`
/// est la ligne `admins = […]` du fichier, ou rien.
fn config(port: u16, admins: &str) -> Config {
    let text = format!(
        "name = \"Chez nous\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n{admins}\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = {port}\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [[categories]]\nname = \"Général\"\n\
         [[categories.channels]]\nname = \"discussion\"\ntype = \"text\"\n\
         [[categories.channels]]\nname = \"salon\"\ntype = \"voice\"\n"
    );
    Config::from_toml(&text).expect("configuration de test valide")
}

async fn server(port: u16, data: &Path) -> RunningServer {
    server_with_admins(port, data, "").await
}

async fn server_with_admins(port: u16, data: &Path, admins: &str) -> RunningServer {
    start(ServerOptions::new(config(port, admins), data.to_path_buf()))
        .await
        .expect("démarrage du serveur")
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("port libre");
    listener.local_addr().expect("adresse").port()
}

async fn app(dir: &Path) -> AppHandle {
    let manager = ManagerOptions {
        reconnect: ReconnectPolicy {
            initial: Duration::from_millis(100),
            max: Duration::from_millis(500),
        },
        ..ManagerOptions::default()
    };
    launch(AppConfig {
        data_dir: dir.to_path_buf(),
        zone: TimeZoneChoice::Fixed(0),
        manager,
    })
    .await
    .expect("lancement de l'application")
}

/// Attend un écran vérifiant `done`.
async fn wait(
    views: &mut watch::Receiver<Arc<AppView>>,
    what: &str,
    done: impl Fn(&AppView) -> bool,
) -> Arc<AppView> {
    let waiting = async {
        loop {
            let view = views.borrow_and_update().clone();
            if done(&view) {
                return view;
            }
            views.changed().await.expect("moteur actif");
        }
    };
    match tokio::time::timeout(WAIT, waiting).await {
        Ok(view) => view,
        Err(_) => panic!("attendu : {what} ; dernier écran : {:#?}", views.borrow()),
    }
}

fn shown_server(view: &AppView) -> Option<&ServerView> {
    match &view.main {
        MainView::Server(server) => Some(server),
        MainView::Empty | MainView::Offline(_) => None,
    }
}

fn history(view: &AppView) -> Option<(usize, HistoryView)> {
    let chat = shown_server(view)?.chat.as_ref()?;
    Some((chat.messages.len(), chat.history))
}

/// Ajoute le serveur par le formulaire, comme l'utilisateur.
fn add_server(app: &AppHandle, port: u16, nickname: &str) {
    app.send(Intent::OpenAddServer);
    app.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
    app.send(Intent::Edit(Field::Port, port.to_string()));
    app.send(Intent::Edit(Field::Nickname, nickname.into()));
    app.send(Intent::ConfirmAddServer);
}

/// Identité d'un autre utilisateur, dans son propre dossier.
fn other_identity() -> (Identity, TempDir) {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let (identity, _) = Identity::load_or_create(dir.path()).expect("identité");
    (identity, dir)
}

/// Autre utilisateur, connecté directement.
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
    let body = MessageBody::new(text).expect("message valide");
    connection
        .send_message(channel, body)
        .await
        .expect("message envoyé");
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
    // Historique complet (F53) : alice, arrivée après, lit les anciens messages.
    bob.set_channel_history(accueil, HistoryMode::Full)
        .await
        .expect("historique complet");
    for index in 0..120 {
        say(&mut bob, accueil, &format!("ancien {index}")).await;
    }

    let dir = tempfile::tempdir().expect("dossier temporaire");
    let app = app(dir.path()).await;
    let mut views = app.views();
    add_server(&app, port, "alice");
    let view = wait(&mut views, "première page", |view| {
        view.modal.is_none() && history(view) == Some((50, HistoryView::More))
    })
    .await;
    assert_eq!(view.servers[0].name, "Chez nous");
    let saved = ServerList::load(dir.path()).expect("liste enregistrée");
    assert_eq!(saved.iter().count(), 1);
    assert!(dir.path().join(SERVER_LIST_FILE).exists());

    app.send(Intent::LoadOlder);
    wait(&mut views, "deuxième page", |view| {
        history(view) == Some((100, HistoryView::More))
    })
    .await;
    app.send(Intent::LoadOlder);
    let view = wait(&mut views, "début du canal", |view| {
        history(view) == Some((120, HistoryView::Complete))
    })
    .await;
    let first = &shown_server(&view)
        .expect("serveur")
        .chat
        .as_ref()
        .expect("chat")
        .messages[0];
    assert_eq!(
        (first.author.as_str(), first.body.as_str()),
        ("bob", "ancien 0")
    );

    // Autre canal : non-lu, au canal et au serveur (F35).
    say(&mut bob, discussion, "tu es là ?").await;
    let view = wait(&mut views, "non-lu", |view| {
        unread(view, "discussion").as_deref() == Some("1")
    })
    .await;
    assert_eq!(view.servers[0].unread.as_deref(), Some("1"));
    // Canal affiché : le message arrive en temps réel et reste lu.
    say(&mut bob, accueil, "en direct").await;
    let view = wait(&mut views, "message en direct", |view| {
        history(view).is_some_and(|(count, _)| count == 121)
    })
    .await;
    assert_eq!(unread(&view, "accueil"), None);
    // Ouvrir le canal le marque lu.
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
    wait(&mut views, "serveur ajouté", |view| {
        shown_server(view).is_some()
    })
    .await;
    first.shutdown().await;

    // Même adresse, autre certificat.
    let second_data = tempfile::tempdir().expect("dossier temporaire");
    let impostor = server(port, second_data.path()).await;
    let new = impostor.certificate_fingerprint().to_owned();
    let view = wait(&mut views, "alerte d'empreinte", |view| {
        matches!(view.modal, Some(ModalView::Fingerprint(_)))
    })
    .await;
    let Some(ModalView::Fingerprint(alert)) = &view.modal else {
        unreachable!("alerte vérifiée par l'attente");
    };
    assert_eq!((&alert.expected, &alert.presented), (&old, &new));

    app.send(Intent::TrustCertificate);
    wait(
        &mut views,
        "reconnecté avec le nouveau certificat",
        |view| {
            view.modal.is_none() && shown_server(view).is_some_and(|server| server.banner.is_none())
        },
    )
    .await;
    let known = KnownServers::load(dir.path()).expect("serveurs connus");
    let address = ServerAddress::new("127.0.0.1", port).expect("adresse");
    assert_eq!(known.pinned(&address).map(|pin| pin.to_string()), Some(new));

    app.shutdown().await;
    impostor.shutdown().await;
}
