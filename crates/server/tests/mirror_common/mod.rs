//! Tools for the mirror file tests: a real server that watches a
//! real file, polled often so the tests stay fast.

#![allow(dead_code)]

pub mod options;
pub mod unwritable;

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use disvoice_client_core::Connection;
use disvoice_protocol::{ChannelInfo, ServerMessage, ServerPassword};
use disvoice_server::{RunningServer, ServerOptions, StartError};
use tempfile::TempDir;

use crate::common::settings::OPEN_DEFAULTS;
use crate::common::{Client, start};
use crate::support::wait_for;

/// Polling period in tests.
pub const POLL: Duration = Duration::from_millis(20);

/// Maximum wait time for a file.
pub const WAIT: Duration = Duration::from_secs(10);

/// Enough polls for a change to have been seen if it was to be.
pub const SETTLE: Duration = Duration::from_millis(400);

/// Test folder: the configuration file and the data folder.
pub struct Paths {
    pub dir: TempDir,
    pub file: PathBuf,
    pub data: PathBuf,
}

impl Paths {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("temporary folder");
        let file = dir.path().join("disvoice.toml");
        let data = dir.path().join("data");
        Self { dir, file, data }
    }

    pub fn read(&self) -> String {
        std::fs::read_to_string(&self.file).expect("configuration file")
    }

    /// Writes the file like an editor.
    pub fn write(&self, text: &str) {
        std::fs::write(&self.file, text).expect("file write");
    }

    /// Waits until the file satisfies `wanted`, and returns it.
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
            Err(_) => panic!("file expected, found:\n{}", self.read()),
        }
    }

    /// Files of `backups/`.
    pub fn backups(&self) -> usize {
        std::fs::read_dir(self.data.join("backups")).map_or(0, |entries| entries.count())
    }
}

/// Starts a server on this file, initial password optional.
pub async fn try_start(paths: &Paths, password: Option<&str>) -> Result<RunningServer, StartError> {
    log_buffer();
    let options = ServerOptions {
        poll_interval: POLL,
        initial_password: password.map(|text| ServerPassword::new(text).expect("password")),
        ..ServerOptions::mirrored(paths.file.clone(), paths.data.clone())
    };
    start(options).await
}

pub async fn start_mirrored(paths: &Paths) -> RunningServer {
    try_start(paths, None).await.expect("server start")
}

/// Annotated version 2 file, whose admin is `admin`; `blocks` comes after
/// `[network]`.
pub fn mirror_file(admin: &Client, blocks: &str) -> String {
    format!(
        "# Notes de l'admin, à garder.\nconfig_version = 3\n# Le nom.\nname = \"Miroir\"\n\
         # Le maximum.\nmax_users = 20\n# Les admins.\nadmins = [\"{}\"]\n\
         # Le réseau.\n[network]\n# Adresse.\nbind_address = \"127.0.0.1\"\n\
         # Port WebSocket.\nwebsocket_port = 0\n# Port audio.\naudio_port = 0\n{OPEN_DEFAULTS}{blocks}",
        admin.identity.public_key().to_hex()
    )
}

/// Does a channel of this file have this identifier? The roles have theirs.
pub fn has_channel(text: &str, id: u64) -> bool {
    let blocks = text.split("channels]]\n").skip(1);
    let mut blocks = blocks.filter_map(|block| block.split("\n[").next());
    blocks.any(|block| block.lines().any(|line| line == format!("id = {id}")))
}

/// Commented block of a channel outside any category.
pub fn channel_block(id: Option<u64>, name: &str, kind: &str) -> String {
    let id = id.map_or(String::new(), |id| format!("# Id.\nid = {id}\n"));
    format!(
        "# Le canal {name}.\n[[channels]]\n{id}# Nom.\nname = \"{name}\"\n# Type.\ntype = \"{kind}\"\n"
    )
}

/// Waits for a layout that satisfies `wanted`; returns its channels.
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
        other => panic!("layout expected: {other:?}"),
    }
}

/// Names of the channels.
pub fn names(channels: &[ChannelInfo]) -> Vec<&str> {
    channels
        .iter()
        .map(|channel| channel.name.as_str())
        .collect()
}

/// Logs of all the tests of this binary (F79, F82, F84: what the
/// server reports in its logs). Each test has its own folder: it
/// finds its lines through the path of the file or of the data.
pub fn logs() -> String {
    let buffer = log_buffer();
    let bytes = buffer.lock().unwrap_or_else(PoisonError::into_inner);
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Waits for a log line that satisfies `wanted`, and returns it.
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
        Err(_) => panic!("log line expected, logs:\n{}", logs()),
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
