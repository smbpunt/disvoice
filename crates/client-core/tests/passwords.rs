//! Saved password end to end (F130 to F133), against a real
//! server: relaunch without input, password changed by an admin then
//! asked again and replaced, erased when the server becomes public or is
//! removed, changed or removed by the admin from their own client. The
//! password only appears in `passwords.json`: neither in
//! `servers.json`, nor in the logs.

#![cfg(feature = "share")]

mod common;
mod log_capture;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{WAIT, app, free_port, listed_and_connected, server_with_admins, wait};
use disvoice_client_core::app::{
    AdminIntent, AdminServerIntent, AppHandle, AppView, Field, Intent, ModalView, SettingsTab,
    SettingsView,
};
use disvoice_client_core::{Identity, SERVER_LIST_FILE, SavedServer, ServerAddress, ServerList};
use disvoice_protocol::{Nickname, ServerPassword};
use disvoice_server::RunningServer;
use disvoice_server::ServerOptions;
use tempfile::TempDir;

/// File of saved passwords (F130).
const PASSWORD_FILE: &str = "passwords.json";

const MISSING: &str = "Serveur protégé par mot de passe. Veuillez le saisir.";
const WRONG: &str = "Mot de passe du serveur incorrect";

/// Test client: engine and data folder, kept from one launch to
/// the next.
struct Client {
    app: AppHandle,
    dir: TempDir,
}

impl Client {
    async fn launch(dir: TempDir) -> Self {
        Self {
            app: app(dir.path()).await,
            dir,
        }
    }

    fn send(&self, intent: Intent) {
        assert!(self.app.send(intent), "engine stopped");
    }

    async fn wait(&self, what: &str, done: impl Fn(&AppView) -> bool) -> Arc<AppView> {
        let mut views = self.app.views();
        wait(&mut views, what, done).await
    }

    /// Closes the client then relaunches it on the same folder (F130).
    async fn relaunch(self) -> Self {
        self.app.shutdown().await;
        Self::launch(self.dir).await
    }

    /// Saved passwords, read back from the file: (address, password).
    fn kept(&self) -> Vec<(String, String)> {
        kept_in(self.dir.path())
    }

    /// Waits until the file keeps exactly these passwords.
    async fn until_kept(&self, what: &str, expected: &[&str]) {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let kept = self.kept();
            if kept.iter().map(|(_, password)| password).eq(expected) {
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "expected: {what}; kept: {} entrie(s)",
                kept.len()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

fn kept_in(dir: &Path) -> Vec<(String, String)> {
    let Ok(text) = std::fs::read_to_string(dir.join(PASSWORD_FILE)) else {
        return Vec::new();
    };
    // Unreadable: nothing kept.
    let Ok(file) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    file["servers"]
        .as_array()
        .expect("server list")
        .iter()
        .map(|entry| {
            let field = |name: &str| entry[name].as_str().expect("texte").to_owned();
            (field("address"), field("password"))
        })
        .collect()
}

/// The "Chez nous" server is connected, without a window.
fn connected(view: &AppView) -> bool {
    listed_and_connected(view, "Chez nous")
}

fn prompt_reason(view: &AppView) -> Option<&str> {
    match &view.modal {
        Some(ModalView::Password(prompt)) => Some(&prompt.reason),
        _ => None,
    }
}

/// Server whose admin is Alice (by her key, in the configuration).
/// Also returns the admins line, to restart the server.
async fn protected_setup() -> (RunningServer, TempDir, String, Client) {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let alice_dir = tempfile::tempdir().expect("dossier temporaire");
    let (identity, _) = Identity::load_or_create(alice_dir.path()).expect("identity");
    let admins = format!("admins = [\"{}\"]", identity.public_key().to_hex());
    let server = server_with_admins(free_port(), data.path(), &admins).await;
    let alice = Client::launch(alice_dir).await;
    add_server(&alice, &server, "alice", None).await;
    (server, data, admins, alice)
}

/// Adds the server through the form, with or without a password.
async fn add_server(
    client: &Client,
    server: &RunningServer,
    nickname: &str,
    password: Option<&str>,
) {
    client.send(Intent::OpenAddServer);
    client.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
    let port = server.local_addr().port().to_string();
    client.send(Intent::Edit(Field::Port, port));
    client.send(Intent::Edit(Field::Nickname, nickname.into()));
    if let Some(password) = password {
        client.send(Intent::Edit(Field::Password, password.into()));
    }
    client.send(Intent::ConfirmAddServer);
    client.wait("server added", connected).await;
}

/// The admin protects the server from their client; they keep the new
/// password as soon as the server accepts it (F133).
async fn set_password(alice: &Client, password: &str) {
    alice.send(Intent::Admin(AdminIntent::Open));
    alice.send(Intent::Edit(Field::ServerPassword, password.into()));
    alice.send(Intent::Admin(AdminIntent::Server(
        AdminServerIntent::SetPassword,
    )));
    alice.until_kept("admin's password kept", &[password]).await;
    alice.send(Intent::Cancel);
}

/// The admin makes the server public: their saved password is erased
/// (F133).
async fn make_public(alice: &Client) {
    alice.send(Intent::Admin(AdminIntent::Open));
    alice.send(Intent::Admin(AdminIntent::Server(
        AdminServerIntent::MakePublic,
    )));
    alice.until_kept("admin's password erased", &[]).await;
    alice.send(Intent::Cancel);
}

/// The client asks for the password for this reason (F66); nothing is
/// kept until it is accepted. The right password reconnects and
/// is kept (F131).
async fn answer_prompt(client: &Client, reason: &str, password: &str) {
    client
        .wait("password asked", |view| prompt_reason(view) == Some(reason))
        .await;
    client
        .until_kept("nothing kept before the agreement", &[])
        .await;
    client.send(Intent::Edit(Field::PromptPassword, password.into()));
    client.send(Intent::ConfirmPassword);
    client.wait("reconnected", connected).await;
    client
        .until_kept("accepted password kept", &[password])
        .await;
}

/// Neither `servers.json` nor the logs contain the passwords.
fn assert_nowhere_else(clients: &[&Client], journal: &str, secrets: &[&str]) {
    assert!(!journal.is_empty(), "log captured");
    for client in clients {
        let list =
            std::fs::read_to_string(client.dir.path().join(SERVER_LIST_FILE)).expect("server list");
        for secret in secrets {
            assert!(!list.contains(secret), "password in servers.json");
        }
    }
    for secret in secrets {
        assert!(!journal.contains(secret), "password in the logs");
    }
}

#[cfg(unix)]
fn assert_private(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(dir.join(PASSWORD_FILE))
        .expect("password file")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "readable by the owner only");
}

/// F130, F131, F133: Bob relaunches his client without typing anything; the admin
/// changes the password, Bob sees it asked again (the old one erased), then
/// the new one kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn kept_password_survives_relaunch_and_is_replaced_after_a_change() {
    const FIRST: &str = "t35-premier-secret";
    const SECOND: &str = "t35-second-secret";
    let journal = log_capture::install();
    let (server, data, admins, alice) = protected_setup().await;
    set_password(&alice, FIRST).await;

    let bob = Client::launch(tempfile::tempdir().expect("dossier temporaire")).await;
    add_server(&bob, &server, "bob", Some(FIRST)).await;
    bob.until_kept("typed password kept", &[FIRST]).await;
    let (address, _) = bob.kept().remove(0);
    assert_eq!(address, format!("127.0.0.1:{}", server.local_addr().port()));
    #[cfg(unix)]
    assert_private(bob.dir.path());

    let bob = bob.relaunch().await;
    bob.wait("reconnected without input", connected).await;

    set_password(&alice, SECOND).await;
    let bob = bob.relaunch().await;
    answer_prompt(&bob, WRONG, SECOND).await;
    let bob = bob.relaunch().await;
    bob.wait("reconnected with the new one", connected).await;

    // Automatic reconnection after a cut: nothing is asked.
    let port = server.local_addr().port();
    server.shutdown().await;
    bob.wait("connexion perdue", |view| !connected(view)).await;
    let server = server_with_admins(port, data.path(), &admins).await;
    bob.wait("reconnected without input after the cut", connected)
        .await;
    alice.wait("admin reconnected", connected).await;

    assert_nowhere_else(
        &[&alice, &bob],
        &log_capture::text(&journal),
        &[FIRST, SECOND],
    );
    alice.app.shutdown().await;
    bob.app.shutdown().await;
    server.shutdown().await;
}

/// F132, F133: the saved password is erased when the server becomes
/// public (announced live, or read in the snapshot on connection),
/// when the admin removes it from their client, and when the server is
/// removed from the list.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn kept_password_is_forgotten_when_public_or_removed() {
    const FIRST: &str = "t35-public-un";
    const SECOND: &str = "t35-public-deux";
    const THIRD: &str = "t35-public-trois";
    let journal = log_capture::install();
    let (server, _data, _, alice) = protected_setup().await;
    set_password(&alice, FIRST).await;
    let bob = Client::launch(tempfile::tempdir().expect("dossier temporaire")).await;
    add_server(&bob, &server, "bob", Some(FIRST)).await;
    bob.until_kept("typed password kept", &[FIRST]).await;

    // Became public while Bob is connected.
    make_public(&alice).await;
    bob.until_kept("erased on the announcement", &[]).await;

    // Became public while Bob is away: erased on connection.
    set_password(&alice, SECOND).await;
    let bob = bob.relaunch().await;
    answer_prompt(&bob, MISSING, SECOND).await;
    bob.app.shutdown().await;
    make_public(&alice).await;
    let bob = Client::launch(bob.dir).await;
    bob.wait("connected to the public server", connected).await;
    bob.until_kept("erased on connection", &[]).await;

    // Server removed from the list.
    set_password(&alice, THIRD).await;
    let bob = bob.relaunch().await;
    answer_prompt(&bob, MISSING, THIRD).await;
    let view = bob.wait("server listed", connected).await;
    bob.send(Intent::RemoveServer(view.servers[0].id));
    bob.send(Intent::ConfirmRemoveServer);
    bob.until_kept("erased on removal", &[]).await;

    let secrets = [FIRST, SECOND, THIRD];
    assert_nowhere_else(&[&alice, &bob], &log_capture::text(&journal), &secrets);
    alice.app.shutdown().await;
    bob.app.shutdown().await;
    server.shutdown().await;
}

/// F132: the `Debug` of a connection request does not show the
/// password.
#[test]
fn connect_request_debug_hides_the_password() {
    let request = disvoice_client_core::ConnectRequest {
        address: disvoice_client_core::ServerAddress::new("127.0.0.1", 7443).expect("adresse"),
        nickname: disvoice_protocol::Nickname::new("bob").expect("pseudo"),
        password: Some(disvoice_protocol::ServerPassword::new("t35-debug").expect("mot de passe")),
    };
    assert!(!format!("{request:?}").contains("t35-debug"));
}

/// Server protected from its creation, without admin.
async fn protected_from_start(data: &Path, password: &str) -> RunningServer {
    let mut options = ServerOptions::new(common::config(free_port(), ""), data.to_path_buf());
    options.initial_password = Some(ServerPassword::new(password).expect("mot de passe"));
    disvoice_server::start(options).await.expect("server start")
}

fn identity_message(view: &AppView) -> Option<&str> {
    match &view.modal {
        Some(ModalView::Settings(settings)) => match &**settings {
            SettingsView::Profile(profile) => profile.identity.message.as_deref(),
            SettingsView::Audio(_)
            | SettingsView::Shortcuts(_)
            | SettingsView::Notifications(_)
            | SettingsView::Appearance(_)
            | SettingsView::About(_) => None,
        },
        _ => None,
    }
}

/// F130: after the import of an identity (F03), reconnections made
/// send the saved password, without asking anything.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn kept_password_survives_an_identity_import() {
    const SECRET: &str = "t35-import";
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = protected_from_start(data.path(), SECRET).await;
    let bob = Client::launch(tempfile::tempdir().expect("dossier temporaire")).await;
    add_server(&bob, &server, "bob", Some(SECRET)).await;
    bob.until_kept("password kept", &[SECRET]).await;

    let backup = tempfile::tempdir().expect("dossier temporaire");
    let file = backup.path().join("identite.json");
    bob.send(Intent::OpenSettings);
    bob.send(Intent::ShowSettingsTab(SettingsTab::Profile));
    bob.send(Intent::PathChosen(file.clone()));
    bob.send(Intent::ExportIdentity);
    bob.wait("identity exported", |view| {
        identity_message(view).is_some_and(|text| text.contains("exportée"))
    })
    .await;
    bob.send(Intent::Edit(
        Field::IdentityPath,
        file.display().to_string(),
    ));
    bob.send(Intent::ImportIdentity);
    bob.send(Intent::ConfirmImport);
    bob.wait("identity imported", |view| {
        identity_message(view).is_some_and(|text| text.contains("importée"))
    })
    .await;
    bob.send(Intent::Cancel);
    bob.wait("reconnected without input", connected).await;
    assert_eq!(bob.kept().len(), 1);
    bob.app.shutdown().await;
    server.shutdown().await;
}

/// An unreadable `passwords.json` does not prevent launch: the
/// password is asked again, then kept in a file that is readable again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unreadable_password_file_asks_again() {
    const SECRET: &str = "t35-illisible";
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = protected_from_start(data.path(), SECRET).await;
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let mut list = ServerList::default();
    list.add(SavedServer {
        address: ServerAddress::new("127.0.0.1", server.local_addr().port()).expect("adresse"),
        nickname: Nickname::new("bob").expect("pseudo"),
    });
    list.save(dir.path()).expect("server list");
    std::fs::write(dir.path().join(PASSWORD_FILE), "{pas du json").expect("damaged file");

    let bob = Client::launch(dir).await;
    answer_prompt(&bob, MISSING, SECRET).await;
    bob.app.shutdown().await;
    server.shutdown().await;
}
