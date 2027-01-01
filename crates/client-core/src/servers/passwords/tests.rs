//! Kept passwords, manager side: translation of events,
//! then manager against a real server.

use disvoice_protocol::ServerAccess;

use super::*;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../../server/tests/open_defaults.toml");

fn stopped(reason: StopReason) -> LinkEvent {
    LinkEvent::Status(ConnectionStatus::Stopped(reason))
}

/// F131: only a refusal for the password erases it; another
/// cut keeps it.
#[test]
fn only_a_password_refusal_forgets_it() {
    for code in [ErrorCode::WrongPassword, ErrorCode::PasswordRequired] {
        let refused = stopped(StopReason::Refused(code));
        assert!(password_event(&refused, None) == Some(PasswordEvent::Refused));
    }
    for reason in [
        StopReason::Kicked,
        StopReason::Removed,
        StopReason::Refused(ErrorCode::AuthRequired),
    ] {
        assert!(password_event(&stopped(reason), None).is_none());
    }
    let connecting = LinkEvent::Status(ConnectionStatus::Connecting);
    assert!(password_event(&connecting, None).is_none());
}

/// F132, F133: access announced by the server and accepted change
/// from this client.
#[test]
fn access_changes_and_own_changes_are_followed() {
    let public = LinkEvent::Message(Box::new(ServerMessage::ServerAccessChanged {
        access: ServerAccess::Public,
    }));
    assert!(
        password_event(&public, None) == Some(PasswordEvent::AccessChanged(ServerAccess::Public))
    );
    let secret = ServerPassword::new("sésame").unwrap();
    let set = LinkEvent::PasswordSet(Some(secret.clone()));
    assert!(password_event(&set, None) == Some(PasswordEvent::Changed(Some(&secret))));
    let cleared = LinkEvent::PasswordSet(None);
    assert!(password_event(&cleared, Some(&secret)) == Some(PasswordEvent::Changed(None)));
    assert!(password_event(&LinkEvent::Voice(super::super::VoiceStatus::Left), None).is_none());
}

/// Manager against a real protected server.
mod live {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use disvoice_protocol::{Nickname, ServerPassword};
    use disvoice_server::{Config, RunningServer, ServerOptions, start};
    use tempfile::TempDir;

    use super::OPEN_DEFAULTS;
    use crate::address::ServerAddress;
    use crate::connection::ConnectRequest;
    use crate::identity::Identity;
    use crate::known_servers::KnownServers;
    use crate::passwords::{PASSWORD_FILE, PasswordEvent, SavedPasswords};
    use crate::servers::{
        ManagerOptions, ReconnectPolicy, ServerEventKind, ServerId, ServerManager,
    };

    const WAIT: Duration = Duration::from_secs(30);

    /// Server protected by `password` at its creation; `admins` is the
    /// `admins = […]` line of the file, or nothing.
    pub(super) async fn protected_server(
        data: &Path,
        port: u16,
        admins: &str,
        password: &str,
    ) -> RunningServer {
        let config = Config::from_toml(&format!(
            "name = \"Chez nous\"\nmax_users = 10\n{admins}\n\
             {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = {port}\naudio_port = 0\n\
             [[channels]]\nname = \"accueil\"\ntype = \"text\"\n"
        ))
        .expect("configuration de test valide");
        let mut options = ServerOptions::new(config, data.to_path_buf());
        options.initial_password = Some(ServerPassword::new(password).expect("mot de passe"));
        start(options).await.expect("server start")
    }

    pub(super) fn free_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("port libre");
        listener.local_addr().expect("adresse").port()
    }

    /// User: manager that keeps its passwords in its
    /// folder.
    pub(super) struct Member {
        pub(super) manager: ServerManager,
        pub(super) dir: TempDir,
    }

    impl Member {
        /// Identity created right away (for the admins line), nothing
        /// kept.
        pub(super) fn new() -> (Self, String) {
            let dir = tempfile::tempdir().expect("dossier temporaire");
            let (identity, _) = Identity::load_or_create(dir.path()).expect("identity");
            let key = identity.public_key().to_hex();
            let known = KnownServers::load(dir.path()).expect("serveurs connus");
            let options = ManagerOptions {
                reconnect: ReconnectPolicy {
                    initial: Duration::from_millis(100),
                    max: Duration::from_millis(500),
                },
                ..ManagerOptions::default()
            };
            let (mut manager, _voice) = ServerManager::new(Arc::new(identity), known, options);
            manager.keep_passwords(SavedPasswords::empty(dir.path()));
            (Self { manager, dir }, key)
        }

        /// Keeps this password as if it had already been accepted.
        pub(super) fn keep(&mut self, address: &ServerAddress, password: &str) {
            let mut saved = SavedPasswords::empty(self.dir.path());
            let password = ServerPassword::new(password).expect("mot de passe");
            saved.apply(address, PasswordEvent::Changed(Some(&password)));
            self.manager.keep_passwords(saved);
        }

        /// Adds the server with no typed password.
        pub(super) fn add(&mut self, address: &ServerAddress, nickname: &str) -> ServerId {
            let request = ConnectRequest {
                address: address.clone(),
                nickname: Nickname::new(nickname).expect("pseudo"),
                password: None,
            };
            self.manager.add_server(request).expect("server added")
        }

        /// Reads events until the one that satisfies `done`.
        pub(super) async fn until(&mut self, what: &str, done: impl Fn(&ServerEventKind) -> bool) {
            let reading = async {
                loop {
                    let event = self.manager.next_event().await.expect("gestionnaire actif");
                    if done(&event.kind) {
                        return;
                    }
                }
            };
            tokio::time::timeout(WAIT, reading)
                .await
                .unwrap_or_else(|_| panic!("attendu : {what}"));
        }

        /// Reads events like the application engine: in a
        /// `select!` whose other branch, ready on every turn, often abandons
        /// the reading in progress.
        pub(super) async fn until_interrupted(
            &mut self,
            what: &str,
            done: impl Fn(&ServerEventKind) -> bool,
        ) {
            let reading = async {
                loop {
                    tokio::select! {
                        biased;
                        event = self.manager.next_event() => {
                            let event = event.expect("gestionnaire actif");
                            if done(&event.kind) {
                                return;
                            }
                        }
                        () = tokio::task::yield_now() => {}
                    }
                }
            };
            tokio::time::timeout(WAIT, reading)
                .await
                .unwrap_or_else(|_| panic!("attendu : {what}"));
        }

        /// Passwords of the file.
        pub(super) fn file(&self) -> String {
            std::fs::read_to_string(self.dir.path().join(PASSWORD_FILE)).unwrap_or_default()
        }

        /// Waits until the file satisfies `done`.
        pub(super) async fn until_file(&self, what: &str, done: impl Fn(&str) -> bool) {
            let deadline = tokio::time::Instant::now() + WAIT;
            while !done(&self.file()) {
                assert!(tokio::time::Instant::now() < deadline, "attendu : {what}");
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
    }
}

use disvoice_protocol::{ClientMessage, ServerPassword};
use live::{Member, free_port, protected_server};

use crate::address::ServerAddress;
use crate::servers::ServerEventKind;

fn refused(kind: &ServerEventKind, code: &ErrorCode) -> bool {
    matches!(
        kind,
        ServerEventKind::Status(ConnectionStatus::Stopped(StopReason::Refused(refusal)))
            if refusal == code
    )
}

/// Reading abandoned by the engine while the refused password is
/// erased: the event is not lost (F131), and the file is written.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refusal_survives_an_interrupted_read() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = protected_server(data.path(), free_port(), "", "t35-bon").await;
    let address = ServerAddress::new("127.0.0.1", server.local_addr().port()).expect("adresse");
    let (mut bob, _) = Member::new();
    bob.keep(&address, "t35-ancien");
    bob.add(&address, "bob");
    bob.until_interrupted("refusal delivered", |kind| {
        refused(kind, &ErrorCode::WrongPassword)
    })
    .await;
    bob.until_file("old one erased", |text| !text.contains("t35-ancien"))
        .await;
    server.shutdown().await;
}

fn access_changed(kind: &ServerEventKind, expected: ServerAccess) -> bool {
    matches!(
        kind,
        ServerEventKind::Message(message)
            if matches!(**message, ServerMessage::ServerAccessChanged { access } if access == expected)
    )
}

fn set_password(password: Option<&str>) -> ClientMessage {
    ClientMessage::SetServerPassword {
        password: password.map(|text| ServerPassword::new(text).expect("mot de passe")),
    }
}

/// Password sent by the connection to this server.
fn sent(member: &Member, server: ServerId) -> Option<String> {
    let entry = member.manager.servers.get(&server).expect("server added");
    entry
        .request
        .password
        .as_ref()
        .map(|password| password.as_str().to_owned())
}

/// F133: a refused `set_server_password` (member without rights) changes neither
/// the file nor the sent password.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_password_change_keeps_everything() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = protected_server(data.path(), free_port(), "", "t35-membre").await;
    let address = ServerAddress::new("127.0.0.1", server.local_addr().port()).expect("adresse");
    let (mut bob, _) = Member::new();
    bob.keep(&address, "t35-membre");
    let id = bob.add(&address, "bob");
    bob.until("connected", |kind| {
        matches!(kind, ServerEventKind::Synchronized)
    })
    .await;
    let refused = bob
        .manager
        .request(id, set_password(Some("t35-pirate")))
        .await;
    assert!(refused.is_err(), "a member does not change the password");
    assert_eq!(sent(&bob, id).as_deref(), Some("t35-membre"));
    assert!(bob.file().is_empty(), "nothing rewritten");
    server.shutdown().await;
}

/// F132: kept, then server made public, then protected again: the erased
/// password is no longer sent, neither by the manager nor by the
/// connection that reconnects by itself; the server says "protected", not
/// "incorrect".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_public_server_no_longer_receives_the_old_password() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let (mut alice, key) = Member::new();
    let admins = format!("admins = [\"{key}\"]");
    let server = protected_server(data.path(), free_port(), &admins, "t35-p1").await;
    let port = server.local_addr().port();
    let address = ServerAddress::new("127.0.0.1", port).expect("adresse");
    alice.keep(&address, "t35-p1");
    let admin = alice.add(&address, "alice");
    alice
        .until("admin connected", |kind| {
            matches!(kind, ServerEventKind::Synchronized)
        })
        .await;
    let (mut bob, _) = Member::new();
    bob.keep(&address, "t35-p1");
    let id = bob.add(&address, "bob");
    bob.until("connected", |kind| {
        matches!(kind, ServerEventKind::Synchronized)
    })
    .await;

    alice
        .manager
        .request(admin, set_password(None))
        .await
        .expect("public");
    bob.until("devenu public", |kind| {
        access_changed(kind, ServerAccess::Public)
    })
    .await;
    assert_eq!(sent(&bob, id), None);
    bob.until_file("erased", |text| !text.contains("t35-p1"))
        .await;
    alice
        .manager
        .request(admin, set_password(Some("t35-p2")))
        .await
        .expect("protected again");
    bob.until("protected again", |kind| {
        access_changed(kind, ServerAccess::PasswordProtected)
    })
    .await;

    // The connection reconnects by itself, without the erased password.
    server.shutdown().await;
    let server = protected_server(data.path(), port, &admins, "inutilisé").await;
    bob.until("asked again as missing", |kind| {
        refused(kind, &ErrorCode::PasswordRequired)
    })
    .await;
    server.shutdown().await;
}
