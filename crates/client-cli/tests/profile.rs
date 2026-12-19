//! Profile from the command line against a real server (F278, F280, F281,
//! F285, F286): own nickname changed, status of the connected shown (an
//! invisible member absent), messages read with the current nicknames,
//! status chosen for a long connection, renames followed by `chat
//! listen`, refusal as a failing exit code.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use disvoice_client_core::{ConnectRequest, Connection, Identity, KnownServers, connect};
use disvoice_protocol::{
    ClientMessage, Nickname, ProfileEvent, ProfileRequest, ServerMessage, Status,
};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use tempfile::TempDir;

const CLI: &str = env!("CARGO_BIN_EXE_disvoice-cli");
const WAIT: Duration = Duration::from_secs(15);

/// Arguments `--data-dir dir <command> <address> --nickname clio <rest>`.
fn arguments(dir: &Path, server: &RunningServer, command: &str, rest: &[&str]) -> Vec<String> {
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
async fn run(dir: &Path, server: &RunningServer, command: &str, rest: &[&str]) -> Output {
    let args = arguments(dir, server, command, rest);
    tokio::task::spawn_blocking(move || Command::new(CLI).args(args).output())
        .await
        .unwrap()
        .unwrap()
}

/// Runs the command line; its standard output, once it succeeded.
async fn cli(dir: &Path, server: &RunningServer, command: &str, rest: &[&str]) -> String {
    let output = run(dir, server, command, rest).await;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    stdout
}

/// A long command line process, killed when the test ends, even if a wait
/// panics; its output lines arrive on `lines`.
struct Running {
    child: Child,
    lines: mpsc::Receiver<String>,
}

impl Running {
    fn spawn(args: Vec<String>) -> Self {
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
    async fn line_with(&self, text: &str) -> String {
        let deadline = std::time::Instant::now() + WAIT;
        loop {
            match self.lines.try_recv() {
                Ok(line) if line.contains(text) => return line,
                Ok(_) => {}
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

async fn server(data: &TempDir) -> RunningServer {
    let config = Config::from_toml(
        "name = \"Test\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
    )
    .unwrap();
    start(ServerOptions::new(config, data.path().to_path_buf()))
        .await
        .unwrap()
}

async fn member(server: &RunningServer, nickname: &str) -> Connection {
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
async fn ask(connection: &mut Connection, request: ProfileRequest) {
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

async fn wait_for<T>(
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

/// F278, F280, F281, F285, F286: the command line renames itself, lists
/// the connected with their status (Carol, invisible, absent), and reads a
/// message with the current nicknames of its author and of the mentioned
/// member.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nickname_status_and_shown_text_from_the_command_line() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let dir = tempfile::tempdir().unwrap();
    let mut bob = member(&server, "bob").await;
    let channel = bob.welcome().server.channels[0].id.to_string();
    let away = ProfileRequest::SetStatus {
        status: Status::Away,
    };
    ask(&mut bob, away).await;
    let mut carol = member(&server, "carol").await;
    let invisible = ProfileRequest::SetStatus {
        status: Status::Invisible,
    };
    ask(&mut carol, invisible).await;

    cli(
        dir.path(),
        &server,
        "chat",
        &["send", &channel, "@bob salut"],
    )
    .await;
    cli(dir.path(), &server, "profile", &["set-nickname", "clea"]).await;
    let rename = ProfileRequest::SetNickname {
        user_id: bob.welcome().user_id,
        nickname: Nickname::new("robert").unwrap(),
    };
    ask(&mut bob, rename).await;

    let history = cli(dir.path(), &server, "chat", &["history", &channel]).await;
    assert!(history.contains(" clea : @robert salut"), "{history}");
    let listed = cli(dir.path(), &server, "channels", &["list"]).await;
    assert!(listed.contains(" robert (Member, absent)"), "{listed}");
    assert!(listed.contains(" clea (Member, en ligne)"), "{listed}");
    assert!(
        !listed.contains("carol"),
        "the invisible is absent: {listed}"
    );
    server.shutdown().await;
}

/// F285: `connect --status away` announces "Away" to the others.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_long_connection_takes_the_chosen_status() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let dir = tempfile::tempdir().unwrap();
    let mut bob = member(&server, "bob").await;
    let args = arguments(dir.path(), &server, "connect", &["--status", "away"]);
    let _connect = Running::spawn(args);
    let clio = online(&mut bob, "clio").await;
    let status = wait_for(&mut bob, |message| match message {
        ServerMessage::Profile(ProfileEvent::StatusChanged { user_id, status })
            if *user_id == clio =>
        {
            Some(*status)
        }
        _ => None,
    })
    .await;
    assert_eq!(status, Status::Away);
    server.shutdown().await;
}

/// Identifier of `nickname`, once `user_connected` announces it.
async fn online(connection: &mut Connection, nickname: &str) -> disvoice_protocol::UserId {
    wait_for(connection, |message| match message {
        ServerMessage::UserConnected { user } if user.nickname.as_str() == nickname => {
            Some(user.user_id)
        }
        _ => None,
    })
    .await
}

/// F280: `chat listen` shows an author renamed while it listens with the
/// new nickname, here on the edit of an earlier message.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn chat_listen_follows_a_rename() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let dir = tempfile::tempdir().unwrap();
    let mut bob = member(&server, "bob").await;
    let channel = bob.welcome().server.channels[0].id;
    let listen = Running::spawn(arguments(dir.path(), &server, "chat", &["listen"]));
    online(&mut bob, "clio").await;

    let body = |text: &str| disvoice_protocol::MessageBody::new(text).unwrap();
    bob.send_message(channel, body("salut")).await.unwrap();
    let sent = wait_for(&mut bob, |message| match message {
        ServerMessage::MessageCreated { message } => Some(message.id),
        _ => None,
    })
    .await;
    listen.line_with(" bob : salut").await;
    let rename = ProfileRequest::SetNickname {
        user_id: bob.welcome().user_id,
        nickname: Nickname::new("robert").unwrap(),
    };
    ask(&mut bob, rename).await;
    bob.edit_message(sent, body("salut !")).await.unwrap();
    let line = listen.line_with("salut !").await;
    assert!(line.contains(" robert : salut ! (modifié)"), "{line}");
    server.shutdown().await;
}

/// F04, F278: a nickname already taken is refused, and the command fails
/// with a non-zero exit code.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_taken_nickname_fails_the_command() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let dir = tempfile::tempdir().unwrap();
    let _bob = member(&server, "bob").await;
    let output = run(dir.path(), &server, "profile", &["set-nickname", "bob"]).await;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("NicknameTaken"), "{stderr}");
    server.shutdown().await;
}
