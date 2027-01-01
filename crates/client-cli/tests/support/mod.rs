//! Command line test bench: a real server, members on plain connections,
//! and `disvoice-cli` run to its end or kept running. Each test binary
//! uses only part of it.

#![allow(dead_code)]

#[path = "../../../server/tests/common/open.rs"]
mod open_server;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use disvoice_client_core::{ConnectRequest, Connection, Identity, KnownServers, connect};
use disvoice_protocol::{ClientMessage, Nickname, ProfileRequest, ServerMessage};
use disvoice_server::{Config, RunningServer, ServerOptions};
use open_server::start;
use tempfile::TempDir;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../server/tests/open_defaults.toml");

pub const CLI: &str = env!("CARGO_BIN_EXE_disvoice-cli");
pub const WAIT: Duration = Duration::from_secs(15);

/// Arguments `--data-dir dir <command> <address> --nickname clio <rest>`.
pub fn arguments(dir: &Path, server: &RunningServer, command: &str, rest: &[&str]) -> Vec<String> {
    let mut args = vec![
        "--data-dir".to_owned(),
        dir.display().to_string(),
        command.to_owned(),
        server.local_addr().to_string(),
        "--nickname".to_owned(),
        "clio".to_owned(),
    ];
    args.extend(rest.iter().map(|arg| (*arg).to_owned()));
    args
}

/// Runs the command line outside the runtime, to its end.
pub async fn run(dir: &Path, server: &RunningServer, command: &str, rest: &[&str]) -> Output {
    let args = arguments(dir, server, command, rest);
    tokio::task::spawn_blocking(move || Command::new(CLI).args(args).output())
        .await
        .unwrap()
        .unwrap()
}

/// Runs the command line; its standard output, once it succeeded.
pub async fn cli(dir: &Path, server: &RunningServer, command: &str, rest: &[&str]) -> String {
    let output = run(dir, server, command, rest).await;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    stdout
}

/// A long command line process, killed when the test ends, even if a wait
/// panics; its output lines arrive on `lines`.
pub struct Running {
    child: Child,
    lines: mpsc::Receiver<String>,
}

impl Running {
    pub fn spawn(args: Vec<String>) -> Self {
        let mut child = Command::new(CLI)
            .args(args)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    return;
                }
            }
        });
        Self { child, lines }
    }

    /// The next output line that contains `text`.
    pub async fn line_with(&self, text: &str) -> String {
        let mut lines = self.lines_until(text).await;
        lines.pop().unwrap_or_default()
    }

    /// The next output lines, up to the first that contains `text`, which
    /// is last.
    pub async fn lines_until(&self, text: &str) -> Vec<String> {
        let deadline = std::time::Instant::now() + WAIT;
        let mut seen = Vec::new();
        loop {
            match self.lines.try_recv() {
                Ok(line) => {
                    let found = line.contains(text);
                    seen.push(line);
                    if found {
                        return seen;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    assert!(std::time::Instant::now() < deadline, "no line with {text}");
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                Err(mpsc::TryRecvError::Disconnected) => panic!("output closed before {text}"),
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub async fn server(data: &TempDir) -> RunningServer {
    let config = Config::from_toml(
        &format!("name = \"Test\"\nmax_users = 10\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n"),
    )
    .unwrap();
    start(ServerOptions::new(config, data.path().to_path_buf()))
        .await
        .unwrap()
}

pub async fn member(server: &RunningServer, nickname: &str) -> Connection {
    let dir = tempfile::tempdir().unwrap();
    let mut known = KnownServers::load(dir.path()).unwrap();
    let addr = server.local_addr();
    let request = ConnectRequest {
        address: format!("{addr}").parse().unwrap(),
        nickname: Nickname::new(nickname).unwrap(),
        password: None,
    };
    connect(&request, &Identity::generate().unwrap(), &mut known)
        .await
        .unwrap()
}

/// Sends a request of `connection` and waits for its `ack`.
pub async fn ask(connection: &mut Connection, request: ProfileRequest) {
    let id = connection
        .send(ClientMessage::Profile(request))
        .await
        .unwrap();
    wait_for(connection, |message| match message {
        ServerMessage::Ack { request_id } if *request_id == id => Some(()),
        ServerMessage::Error {
            request_id: Some(request_id),
            error,
        } if *request_id == id => panic!("refused: {error:?}"),
        _ => None,
    })
    .await;
}

pub async fn wait_for<T>(
    connection: &mut Connection,
    mut pick: impl FnMut(&ServerMessage) -> Option<T>,
) -> T {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let message = tokio::time::timeout_at(deadline, connection.next_message())
            .await
            .expect("message expected")
            .unwrap();
        if let Some(found) = pick(&message) {
            return found;
        }
    }
}

/// Identifier of `nickname`, once `user_connected` announces it.
pub async fn online(connection: &mut Connection, nickname: &str) -> disvoice_protocol::UserId {
    wait_for(connection, |message| match message {
        ServerMessage::UserConnected { user } if user.nickname.as_str() == nickname => {
            Some(user.user_id)
        }
        _ => None,
    })
    .await
}
