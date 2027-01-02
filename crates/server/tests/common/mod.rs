//! Tools for integration tests: a real server on a free port and
//! `client-core` clients in temporary folders.

#![allow(dead_code)]

pub mod fake_net;
pub mod fake_site;
pub mod fake_tls;
pub mod open;
pub mod roles;
pub mod settings;

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use disvoice_client_core::{
    ConnectError, ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{Nickname, ServerPassword};
use disvoice_server::{Clock, Config, RunningServer, ServerOptions};
pub use open::start;
use settings::OPEN_DEFAULTS;
use tempfile::TempDir;

/// Minimal configuration, listens on 127.0.0.1 free port. `extra` is
/// added before the `[network]` section.
pub fn config(extra: &str) -> Config {
    config_on_port(0, extra)
}

/// Same configuration, WebSocket port given (0: free port).
pub fn config_on_port(port: u16, extra: &str) -> Config {
    let storage = quiet_disk(extra);
    let text = format!(
        "name = \"Serveur de test\"\nmax_users = 50\n{extra}\n{OPEN_DEFAULTS}{storage}\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = {port}\naudio_port = 0\n"
    );
    Config::from_toml(&text).expect("valid test configuration")
}

/// `[storage]` section that keeps quiet about the disk of the machine: past
/// the threshold, an alert reaches the admins at any time, among the messages
/// that a test compares (F260). Nothing if `extra` has its own.
pub fn quiet_disk(extra: &str) -> &'static str {
    if extra.contains("[storage]") {
        ""
    } else {
        "[storage]\nalert_percent = 100\n"
    }
}

/// Configuration where `admin` is admin through the file (F50).
pub fn config_with_admin(admin: &Client, extra: &str) -> Config {
    let admins = format!(
        "admins = [\"{}\"]\n{extra}",
        admin.identity.public_key().to_hex()
    );
    config(&admins)
}

/// Options of a server on a data folder, whose link previews reach a
/// test network that knows no name: no test contacts a real site.
pub fn options(config: Config, data_dir: &Path) -> ServerOptions {
    ServerOptions {
        outbound: fake_net::FakeWorld::new().outbound,
        ..ServerOptions::new(config, data_dir.to_path_buf())
    }
}

/// Starts a server on a data folder.
pub async fn start_server(config: Config, data_dir: &Path) -> RunningServer {
    start(options(config, data_dir))
        .await
        .expect("server start")
}

/// Starts a server with a given clock.
pub async fn start_server_with_clock(
    config: Config,
    data_dir: &Path,
    clock: Arc<dyn Clock>,
) -> RunningServer {
    let options = ServerOptions {
        clock,
        ..options(config, data_dir)
    };
    start(options).await.expect("server start")
}

/// Password of a new server (F78), like `DISVOICE_INITIAL_PASSWORD`.
pub const PASSWORD: &str = "sésame";

/// Starts a new server protected by [`PASSWORD`], with a given clock.
pub async fn start_protected_server(
    config: Config,
    data_dir: &Path,
    clock: Arc<dyn Clock>,
) -> RunningServer {
    let options = ServerOptions {
        clock,
        initial_password: Some(ServerPassword::new(PASSWORD).expect("valid password")),
        ..options(config, data_dir)
    };
    start(options).await.expect("server start")
}

/// Test client: a folder with its identity and its known servers.
pub struct Client {
    pub dir: TempDir,
    pub identity: Identity,
}

impl Client {
    /// New client, identity generated at first launch (F02).
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("temporary folder");
        let (identity, _) = Identity::load_or_create(dir.path()).expect("identity");
        Self { dir, identity }
    }

    /// Same identity in another folder: a second client of the same
    /// person (reconnection after a restart, for example).
    pub fn twin(&self) -> Self {
        let dir = tempfile::tempdir().expect("temporary folder");
        let file = disvoice_client_core::IDENTITY_FILE;
        std::fs::copy(self.dir.path().join(file), dir.path().join(file)).expect("copy");
        let (identity, _) = Identity::load_or_create(dir.path()).expect("identity");
        Self { dir, identity }
    }

    /// Connects to the server with this nickname and this password.
    pub async fn connect(
        &self,
        server: SocketAddr,
        nickname: &str,
        password: Option<&str>,
    ) -> Result<Connection, ConnectError> {
        let request = ConnectRequest {
            address: address(server),
            nickname: Nickname::new(nickname).expect("valid nickname"),
            password: password.map(|text| ServerPassword::new(text).expect("valid password")),
        };
        let mut known = KnownServers::load(self.dir.path()).expect("known servers");
        connect(&request, &self.identity, &mut known).await
    }
}

/// Client address of a local server.
pub fn address(server: SocketAddr) -> ServerAddress {
    ServerAddress::new(&server.ip().to_string(), server.port()).expect("valid address")
}
