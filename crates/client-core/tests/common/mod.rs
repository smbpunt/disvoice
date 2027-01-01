//! Tools for the app model integration tests: a real
//! server on a free port, the client in a temporary folder, and
//! waiting for a screen.

#![allow(dead_code)]

#[path = "../../../server/tests/common/open.rs"]
pub mod open_server;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use disvoice_client_core::app::{
    AppConfig, AppHandle, AppView, ConnectionBadge, DesktopIntent, Intent, MainView, ServerView,
    TimeZoneChoice, launch,
};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ManagerOptions, ReconnectPolicy,
    ServerAddress, connect,
};
use disvoice_protocol::{
    ClientMessage, ConfigEvent, ConfigRequest, ConfigText, DeletionPolicy, Nickname, ServerMessage,
};
use disvoice_server::{Config, RunningServer, ServerOptions};
use open_server::start;
use tokio::sync::watch;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../server/tests/open_defaults.toml");

pub const WAIT: Duration = Duration::from_secs(30);

/// Text channel outside any category, then "Général" (text and voice); `admins`
/// is the `admins = […]` line of the file, or nothing.
pub fn config(port: u16, admins: &str) -> Config {
    let text = format!(
        "name = \"Chez nous\"\nmax_users = 10\n{admins}\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = {port}\naudio_port = 0\n\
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
        .expect("server start")
}

pub fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("port libre");
    listener.local_addr().expect("adresse").port()
}

/// Idle source of a system without one: the automatic "Away" never plays.
struct NoIdle;

impl disvoice_client_core::presence::IdleSource for NoIdle {
    fn supported(&self) -> bool {
        false
    }

    fn read(&self) -> disvoice_client_core::presence::IdleReading {
        disvoice_client_core::presence::IdleReading::Unavailable
    }
}

pub async fn app(dir: &Path) -> AppHandle {
    let manager = ManagerOptions {
        reconnect: ReconnectPolicy {
            initial: Duration::from_millis(100),
            max: Duration::from_millis(500),
        },
        ..ManagerOptions::default()
    };
    let app = launch(AppConfig {
        data_dir: dir.to_path_buf(),
        zone: TimeZoneChoice::Fixed(0),
        manager,
        share: None,
        about: disvoice_client_core::app::AboutInfo::default(),
        locale: "fr-FR".into(),
        appearance: disvoice_client_core::app::Appearance::Dark,
        idle: Box::new(NoIdle),
        idle_period: disvoice_client_core::app::IDLE_PERIOD,
        desktop: None,
        player: Ok(()),
    })
    .await
    .expect("app launch");
    // The window in the foreground, as the interface says at opening.
    app.send(Intent::Desktop(DesktopIntent::Foreground(true)));
    app
}

/// Waits for a screen satisfying `done`.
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
        Err(_) => panic!("expected: {what}; last screen: {:#?}", views.borrow()),
    }
}

pub fn shown_server(view: &AppView) -> Option<&ServerView> {
    match &view.main {
        MainView::Server(server) => Some(server),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_) => None,
    }
}

/// First server of the list, connected and synchronized (its name is
/// known), with no window open. The client opens on the home (F150):
/// the state is read on the server list, not on the displayed server.
pub fn listed_and_connected(view: &AppView, name: &str) -> bool {
    view.modal.is_none()
        && view
            .servers
            .first()
            .is_some_and(|server| server.badge == ConnectionBadge::Online && server.name == name)
}

/// The admin switches `key` (`enabled` or `groups`) of
/// `[direct_messages]` off in the file, live.
pub async fn switch_direct_off(admin: &mut Connection, key: &str) {
    admin
        .send(ClientMessage::Config(ConfigRequest::GetConfig))
        .await
        .expect("get_config");
    let (toml, revision) = loop {
        if let ServerMessage::Config(ConfigEvent::Config { toml, revision }) =
            admin.next_message().await.unwrap()
        {
            break (toml.as_str().to_owned(), revision);
        }
    };
    let start = toml.find("[direct_messages]").expect("section written");
    let (head, tail) = toml.split_at(start);
    let edited = format!(
        "{head}{}",
        tail.replacen(&format!("{key} = true"), &format!("{key} = false"), 1)
    );
    assert_ne!(edited, toml, "switched");
    admin
        .send(ClientMessage::Config(ConfigRequest::ApplyConfig {
            toml: ConfigText::new(edited).unwrap(),
            base_revision: revision,
            deletions: DeletionPolicy::Refuse,
        }))
        .await
        .expect("apply_config");
    loop {
        match admin.next_message().await.unwrap() {
            ServerMessage::Config(ConfigEvent::ConfigApplied { .. }) => return,
            ServerMessage::Error { error, .. } => panic!("refused: {error:?}"),
            _ => {}
        }
    }
}

/// The admin's identity and its raw connection, like the MCP.
pub async fn admin_connection(dir: &Path, identity: &Identity, port: u16) -> Connection {
    let mut known = KnownServers::load(dir).unwrap();
    let request = ConnectRequest {
        address: ServerAddress::new("127.0.0.1", port).unwrap(),
        nickname: Nickname::new("root").unwrap(),
        password: None,
    };
    connect(&request, identity, &mut known).await.unwrap()
}
