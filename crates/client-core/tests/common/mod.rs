//! Outils des tests d'intégration du modèle d'application : un vrai
//! serveur sur un port libre, le client dans un dossier temporaire, et
//! l'attente d'un écran.

#![allow(dead_code)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use disvoice_client_core::app::{
    AppConfig, AppHandle, AppView, ConnectionBadge, MainView, ServerView, TimeZoneChoice, launch,
};
use disvoice_client_core::{ManagerOptions, ReconnectPolicy};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use tokio::sync::watch;

pub const WAIT: Duration = Duration::from_secs(30);

/// Canal texte hors catégorie, puis « Général » (texte et vocal) ; `admins`
/// est la ligne `admins = […]` du fichier, ou rien.
pub fn config(port: u16, admins: &str) -> Config {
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

pub async fn server(port: u16, data: &Path) -> RunningServer {
    server_with_admins(port, data, "").await
}

pub async fn server_with_admins(port: u16, data: &Path, admins: &str) -> RunningServer {
    start(ServerOptions::new(config(port, admins), data.to_path_buf()))
        .await
        .expect("démarrage du serveur")
}

pub fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("port libre");
    listener.local_addr().expect("adresse").port()
}

pub async fn app(dir: &Path) -> AppHandle {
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
        share: None,
        about: disvoice_client_core::app::AboutInfo::default(),
        locale: "fr-FR".into(),
        appearance: disvoice_client_core::app::Appearance::Dark,
    })
    .await
    .expect("lancement de l'application")
}

/// Attend un écran vérifiant `done`.
pub async fn wait(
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

pub fn shown_server(view: &AppView) -> Option<&ServerView> {
    match &view.main {
        MainView::Server(server) => Some(server),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_) => None,
    }
}

/// Premier serveur de la liste connecté et synchronisé (son nom est
/// connu), sans fenêtre ouverte. Le client s'ouvre sur l'accueil (F150) :
/// l'état se lit sur la liste des serveurs, pas sur le serveur affiché.
pub fn listed_and_connected(view: &AppView, name: &str) -> bool {
    view.modal.is_none()
        && view
            .servers
            .first()
            .is_some_and(|server| server.badge == ConnectionBadge::Online && server.name == name)
}
