//! Outils des tests du fichier miroir : un vrai serveur qui surveille un
//! vrai fichier, scruté souvent pour que les tests restent rapides.

#![allow(dead_code)]

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use disvoice_client_core::Connection;
use disvoice_protocol::{ChannelInfo, ServerMessage, ServerPassword};
use disvoice_server::{RunningServer, ServerOptions, StartError, start};
use tempfile::TempDir;

use crate::common::Client;
use crate::support::wait_for;

/// Période de scrutation en test.
pub const POLL: Duration = Duration::from_millis(20);

/// Délai maximal d'attente d'un fichier.
pub const WAIT: Duration = Duration::from_secs(10);

/// Assez de scrutations pour qu'un changement ait été vu s'il devait l'être.
pub const SETTLE: Duration = Duration::from_millis(400);

/// Dossier de test : le fichier de configuration et le dossier de données.
pub struct Paths {
    pub dir: TempDir,
    pub file: PathBuf,
    pub data: PathBuf,
}

impl Paths {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("dossier temporaire");
        let file = dir.path().join("disvoice.toml");
        let data = dir.path().join("data");
        Self { dir, file, data }
    }

    pub fn read(&self) -> String {
        std::fs::read_to_string(&self.file).expect("fichier de configuration")
    }

    /// Écrit le fichier comme un éditeur.
    pub fn write(&self, text: &str) {
        std::fs::write(&self.file, text).expect("écriture du fichier");
    }

    /// Attend que le fichier vérifie `wanted`, et le rend.
    pub async fn file_until(&self, wanted: impl Fn(&str) -> bool) -> String {
        let waiting = async {
            loop {
                if let Ok(text) = std::fs::read_to_string(&self.file)
                    && wanted(&text)
                {
                    return text;
                }
                tokio::time::sleep(POLL).await;
            }
        };
        match tokio::time::timeout(WAIT, waiting).await {
            Ok(text) => text,
            Err(_) => panic!("fichier attendu, trouvé :\n{}", self.read()),
        }
    }

    /// Fichiers de `backups/`.
    pub fn backups(&self) -> usize {
        std::fs::read_dir(self.data.join("backups")).map_or(0, |entries| entries.count())
    }
}

/// Démarre un serveur sur ce fichier, mot de passe initial éventuel.
pub async fn try_start(paths: &Paths, password: Option<&str>) -> Result<RunningServer, StartError> {
    log_buffer();
    let options = ServerOptions {
        poll_interval: POLL,
        initial_password: password.map(|text| ServerPassword::new(text).expect("mot de passe")),
        ..ServerOptions::mirrored(paths.file.clone(), paths.data.clone())
    };
    start(options).await
}

pub async fn start_mirrored(paths: &Paths) -> RunningServer {
    try_start(paths, None).await.expect("démarrage du serveur")
}

/// Fichier version 2 annoté, dont `admin` est admin ; `blocks` vient après
/// `[network]`.
pub fn mirror_file(admin: &Client, blocks: &str) -> String {
    format!(
        "# Notes de l'admin, à garder.\nconfig_version = 2\n# Le nom.\nname = \"Miroir\"\n\
         # Le maximum.\nmax_users = 20\n# Le débit.\ndefault_bitrate_kbps = 64\n\
         # Les admins.\nadmins = [\"{}\"]\n\
         # Le réseau.\n[network]\n# Adresse.\nbind_address = \"127.0.0.1\"\n\
         # Port WebSocket.\nwebsocket_port = 0\n# Port audio.\naudio_port = 0\n{blocks}",
        admin.identity.public_key().to_hex()
    )
}

/// Bloc commenté d'un canal hors catégorie.
pub fn channel_block(id: Option<u64>, name: &str, kind: &str) -> String {
    let id = id.map_or(String::new(), |id| format!("# Id.\nid = {id}\n"));
    format!(
        "# Le canal {name}.\n[[channels]]\n{id}# Nom.\nname = \"{name}\"\n# Type.\ntype = \"{kind}\"\n"
    )
}

/// Attend une disposition qui vérifie `wanted` ; rend ses canaux.
pub async fn layout_until(
    connection: &mut Connection,
    wanted: impl Fn(&[ChannelInfo]) -> bool,
) -> Vec<ChannelInfo> {
    let message = wait_for(connection, |message| {
        matches!(message, ServerMessage::LayoutChanged { channels, .. } if wanted(channels))
    })
    .await;
    match message {
        ServerMessage::LayoutChanged { channels, .. } => channels,
        other => panic!("disposition attendue : {other:?}"),
    }
}

/// Noms des canaux.
pub fn names(channels: &[ChannelInfo]) -> Vec<&str> {
    channels
        .iter()
        .map(|channel| channel.name.as_str())
        .collect()
}

/// Journaux de tous les tests de ce binaire (F79, F82, F84 : ce que le
/// serveur signale dans ses logs). Chaque test a son propre dossier : il
/// retrouve ses lignes par le chemin du fichier ou des données.
pub fn logs() -> String {
    let buffer = log_buffer();
    let bytes = buffer.lock().unwrap_or_else(PoisonError::into_inner);
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Attend une ligne de journal qui vérifie `wanted`, et la rend.
pub async fn log_until(wanted: impl Fn(&str) -> bool) -> String {
    let waiting = async {
        loop {
            if let Some(line) = logs().lines().find(|line| wanted(line)) {
                return line.to_owned();
            }
            tokio::time::sleep(POLL).await;
        }
    };
    match tokio::time::timeout(WAIT, waiting).await {
        Ok(line) => line,
        Err(_) => panic!("ligne de journal attendue, journaux :\n{}", logs()),
    }
}

fn log_buffer() -> Arc<Mutex<Vec<u8>>> {
    static BUFFER: OnceLock<Arc<Mutex<Vec<u8>>>> = OnceLock::new();
    BUFFER
        .get_or_init(|| {
            let buffer = Arc::new(Mutex::new(Vec::new()));
            let writer = Arc::clone(&buffer);
            let _ = tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::INFO)
                .with_writer(move || Capture(Arc::clone(&writer)))
                .try_init();
            buffer
        })
        .clone()
}

struct Capture(Arc<Mutex<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
