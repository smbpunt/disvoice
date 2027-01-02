//! MCP test bench: a real Disvoice server, `disvoice-mcp init`, and a
//! minimal MCP client over the pipes of `disvoice-mcp serve`. Each test
//! binary uses only part of it.

#![allow(dead_code)]

#[path = "../../../server/tests/common/open.rs"]
mod open_server;

use std::path::Path;
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::PublicKey;
use disvoice_server::{Config, ManualClock, RunningServer, ServerOptions};
use open_server::start;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../server/tests/open_defaults.toml");

pub const WAIT: Duration = Duration::from_secs(20);

pub const BINARY: &str = env!("CARGO_BIN_EXE_disvoice-mcp");

/// Server with one text channel; `admin` is an admin if given.
pub async fn server(data: &TempDir, admin: Option<PublicKey>) -> RunningServer {
    server_clocked(data, admin, None).await
}

/// Same, on `clock` when given.
pub async fn server_clocked(
    data: &TempDir,
    admin: Option<PublicKey>,
    clock: Option<Arc<ManualClock>>,
) -> RunningServer {
    let admins = admin.map_or(String::new(), |key| format!("admins = [\"{key}\"]\n"));
    let config = Config::from_toml(&format!(
        "name = \"Test\"\nmax_users = 10\n{admins}\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n"
    ))
    .unwrap();
    let mut options = ServerOptions::new(config, data.path().to_path_buf());
    if let Some(clock) = clock {
        options.clock = clock;
    }
    start(options).await.unwrap()
}

pub fn address(server: &RunningServer) -> String {
    server.local_addr().to_string()
}

pub async fn init(dir: &Path, server: &RunningServer) -> Output {
    init_at(dir, &address(server)).await
}

pub async fn init_at(dir: &Path, address: &str) -> Output {
    let run = Command::new(BINARY)
        .args(["init", address, "--data-dir"])
        .arg(dir)
        .env_remove("DISVOICE_SERVER_PASSWORD")
        .output();
    tokio::time::timeout(WAIT, run).await.unwrap().unwrap()
}

/// Minimal MCP client: one JSON-RPC request per line.
pub struct Mcp {
    pub child: Child,
    pub stdin: ChildStdin,
    pub stdout: Lines<BufReader<ChildStdout>>,
}

impl Mcp {
    pub fn spawn(dir: &Path, server: &RunningServer) -> Self {
        Self::spawn_at(dir, &address(server), Stdio::null())
    }

    /// Same, for any address, its logs going to `logs`.
    pub fn spawn_at(dir: &Path, address: &str, logs: Stdio) -> Self {
        let mut child = Command::new(BINARY)
            .args(["serve", address, "--data-dir"])
            .arg(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(logs)
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap()).lines();
        Self {
            child,
            stdin,
            stdout,
        }
    }

    pub async fn send(&mut self, message: Value) {
        let line = format!("{message}\n");
        self.stdin.write_all(line.as_bytes()).await.unwrap();
        self.stdin.flush().await.unwrap();
    }

    /// Sends a request and returns its result; every line read must be
    /// JSON-RPC.
    pub async fn request(&mut self, id: u64, method: &str, params: Value) -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.send(request).await;
        loop {
            let line = tokio::time::timeout(WAIT, self.stdout.next_line())
                .await
                .unwrap()
                .unwrap()
                .expect("expected a reply");
            let message: Value = serde_json::from_str(&line).expect("JSON-RPC line");
            assert_eq!(message["jsonrpc"], "2.0", "{line}");
            if message["id"] == json!(id) {
                assert!(message.get("error").is_none(), "{line}");
                return message["result"].clone();
            }
        }
    }

    pub async fn call(&mut self, id: u64, name: &str, arguments: Value) -> (bool, String) {
        let params = json!({ "name": name, "arguments": arguments });
        let result = self.request(id, "tools/call", params).await;
        let text = result["content"][0]["text"].as_str().unwrap().to_owned();
        (result["isError"] == json!(true), text)
    }

    /// Spawns `serve` and plays the MCP initialization.
    pub async fn start(dir: &Path, server: &RunningServer) -> Self {
        let mut mcp = Self::spawn(dir, server);
        mcp.initialize().await;
        mcp
    }

    /// Plays the MCP initialization.
    pub async fn initialize(&mut self) {
        let client = json!({ "name": "test", "version": "1.0" });
        let params =
            json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": client });
        self.request(1, "initialize", params).await;
        self.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .await;
    }

    /// Closes the input; the MCP must exit cleanly.
    pub async fn stop(mut self) {
        drop(self.stdin);
        let status = tokio::time::timeout(WAIT, self.child.wait()).await.unwrap();
        assert!(status.unwrap().success());
    }
}
