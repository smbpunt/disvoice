//! Outils des tests d'intégration : un vrai serveur sur un port libre et des
//! clients `client-core` dans des dossiers temporaires.

#![allow(dead_code)]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use disvoice_client_core::{
    ConnectError, ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{Nickname, ServerPassword};
use disvoice_server::{Clock, Config, RunningServer, ServerOptions, start};
use tempfile::TempDir;

/// Configuration minimale, écoute sur 127.0.0.1 port libre. `extra` est
/// ajouté avant la section `[network]`.
pub fn config(extra: &str) -> Config {
    config_on_port(0, extra)
}

/// Même configuration, port WebSocket donné (0 : port libre).
pub fn config_on_port(port: u16, extra: &str) -> Config {
    let text = format!(
        "name = \"Serveur de test\"\nmax_users = 50\ndefault_bitrate_kbps = 64\n{extra}\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = {port}\naudio_port = 0\n"
    );
    Config::from_toml(&text).expect("configuration de test valide")
}

/// Configuration où `admin` est admin par le fichier (F50).
pub fn config_with_admin(admin: &Client, extra: &str) -> Config {
    let admins = format!(
        "admins = [\"{}\"]\n{extra}",
        admin.identity.public_key().to_hex()
    );
    config(&admins)
}

/// Démarre un serveur sur un dossier de données.
pub async fn start_server(config: Config, data_dir: &Path) -> RunningServer {
    start(ServerOptions::new(config, data_dir.to_path_buf()))
        .await
        .expect("démarrage du serveur")
}

/// Démarre un serveur avec une horloge donnée.
pub async fn start_server_with_clock(
    config: Config,
    data_dir: &Path,
    clock: Arc<dyn Clock>,
) -> RunningServer {
    let options = ServerOptions {
        clock,
        ..ServerOptions::new(config, data_dir.to_path_buf())
    };
    start(options).await.expect("démarrage du serveur")
}

/// Mot de passe d'un serveur neuf (F78), comme `DISVOICE_INITIAL_PASSWORD`.
pub const PASSWORD: &str = "sésame";

/// Démarre un serveur neuf protégé par [`PASSWORD`], avec une horloge donnée.
pub async fn start_protected_server(
    config: Config,
    data_dir: &Path,
    clock: Arc<dyn Clock>,
) -> RunningServer {
    let options = ServerOptions {
        clock,
        initial_password: Some(ServerPassword::new(PASSWORD).expect("mot de passe valide")),
        ..ServerOptions::new(config, data_dir.to_path_buf())
    };
    start(options).await.expect("démarrage du serveur")
}

/// Client de test : un dossier avec son identité et ses serveurs connus.
pub struct Client {
    pub dir: TempDir,
    pub identity: Identity,
}

impl Client {
    /// Nouveau client, identité générée au premier lancement (F02).
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("dossier temporaire");
        let (identity, _) = Identity::load_or_create(dir.path()).expect("identité");
        Self { dir, identity }
    }

    /// Même identité dans un autre dossier : un second client de la même
    /// personne (reconnexion après un redémarrage, par exemple).
    pub fn twin(&self) -> Self {
        let dir = tempfile::tempdir().expect("dossier temporaire");
        let file = disvoice_client_core::IDENTITY_FILE;
        std::fs::copy(self.dir.path().join(file), dir.path().join(file)).expect("copie");
        let (identity, _) = Identity::load_or_create(dir.path()).expect("identité");
        Self { dir, identity }
    }

    /// Se connecte au serveur avec ce pseudo et ce mot de passe.
    pub async fn connect(
        &self,
        server: SocketAddr,
        nickname: &str,
        password: Option<&str>,
    ) -> Result<Connection, ConnectError> {
        let request = ConnectRequest {
            address: address(server),
            nickname: Nickname::new(nickname).expect("pseudo valide"),
            password: password.map(|text| ServerPassword::new(text).expect("mot de passe valide")),
        };
        let mut known = KnownServers::load(self.dir.path()).expect("serveurs connus");
        connect(&request, &self.identity, &mut known).await
    }
}

/// Adresse client d'un serveur local.
pub fn address(server: SocketAddr) -> ServerAddress {
    ServerAddress::new(&server.ip().to_string(), server.port()).expect("adresse valide")
}
