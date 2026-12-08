//! Mot de passe gardé de bout en bout (F130 à F133), contre un vrai
//! serveur : relance sans saisie, mot de passe changé par un admin puis
//! redemandé et remplacé, effacé quand le serveur devient public ou est
//! retiré, changé ou retiré par l'admin depuis son propre client. Le
//! mot de passe n'apparaît que dans `passwords.json` : ni dans
//! `servers.json`, ni dans les journaux.

#![cfg(feature = "share")]

mod common;
mod log_capture;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{WAIT, app, free_port, listed_and_connected, server_with_admins, wait};
use disvoice_client_core::app::{
    AdminIntent, AppHandle, AppView, Field, Intent, ModalView, SettingsTab, SettingsView,
};
use disvoice_client_core::{Identity, SERVER_LIST_FILE, SavedServer, ServerAddress, ServerList};
use disvoice_protocol::{Nickname, ServerPassword};
use disvoice_server::RunningServer;
use disvoice_server::ServerOptions;
use tempfile::TempDir;

/// Fichier des mots de passe gardés (F130).
const PASSWORD_FILE: &str = "passwords.json";

const MISSING: &str = "Serveur protégé par mot de passe. Veuillez le saisir.";
const WRONG: &str = "Mot de passe du serveur incorrect";

/// Client de test : moteur et dossier de données, gardé d'un lancement à
/// l'autre.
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
        assert!(self.app.send(intent), "moteur arrêté");
    }

    async fn wait(&self, what: &str, done: impl Fn(&AppView) -> bool) -> Arc<AppView> {
        let mut views = self.app.views();
        wait(&mut views, what, done).await
    }

    /// Ferme le client puis le relance sur le même dossier (F130).
    async fn relaunch(self) -> Self {
        self.app.shutdown().await;
        Self::launch(self.dir).await
    }

    /// Mots de passe gardés, relus dans le fichier : (adresse, mot de passe).
    fn kept(&self) -> Vec<(String, String)> {
        kept_in(self.dir.path())
    }

    /// Attend que le fichier garde exactement ces mots de passe.
    async fn until_kept(&self, what: &str, expected: &[&str]) {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let kept = self.kept();
            if kept.iter().map(|(_, password)| password).eq(expected) {
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "attendu : {what} ; gardés : {} entrée(s)",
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
    // Illisible : rien de gardé.
    let Ok(file) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    file["servers"]
        .as_array()
        .expect("liste des serveurs")
        .iter()
        .map(|entry| {
            let field = |name: &str| entry[name].as_str().expect("texte").to_owned();
            (field("address"), field("password"))
        })
        .collect()
}

/// Le serveur « Chez nous » est connecté, sans fenêtre.
fn connected(view: &AppView) -> bool {
    listed_and_connected(view, "Chez nous")
}

fn prompt_reason(view: &AppView) -> Option<&str> {
    match &view.modal {
        Some(ModalView::Password(prompt)) => Some(&prompt.reason),
        _ => None,
    }
}

/// Serveur dont Alice est admin (par sa clé, dans la configuration).
/// Rend aussi la ligne des admins, pour redémarrer le serveur.
async fn protected_setup() -> (RunningServer, TempDir, String, Client) {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let alice_dir = tempfile::tempdir().expect("dossier temporaire");
    let (identity, _) = Identity::load_or_create(alice_dir.path()).expect("identité");
    let admins = format!("admins = [\"{}\"]", identity.public_key().to_hex());
    let server = server_with_admins(free_port(), data.path(), &admins).await;
    let alice = Client::launch(alice_dir).await;
    add_server(&alice, &server, "alice", None).await;
    (server, data, admins, alice)
}

/// Ajoute le serveur par le formulaire, avec ou sans mot de passe.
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
    client.wait("serveur ajouté", connected).await;
}

/// L'admin protège le serveur depuis son client ; il garde le nouveau mot
/// de passe dès que le serveur l'accepte (F133).
async fn set_password(alice: &Client, password: &str) {
    alice.send(Intent::Admin(AdminIntent::Open));
    alice.send(Intent::Edit(Field::ServerPassword, password.into()));
    alice.send(Intent::Admin(AdminIntent::SetPassword));
    alice
        .until_kept("mot de passe de l'admin gardé", &[password])
        .await;
    alice.send(Intent::Cancel);
}

/// L'admin rend le serveur public : son mot de passe gardé est effacé
/// (F133).
async fn make_public(alice: &Client) {
    alice.send(Intent::Admin(AdminIntent::Open));
    alice.send(Intent::Admin(AdminIntent::MakePublic));
    alice
        .until_kept("mot de passe de l'admin effacé", &[])
        .await;
    alice.send(Intent::Cancel);
}

/// Le client demande le mot de passe pour cette raison (F66) ; rien n'est
/// gardé tant qu'il n'est pas accepté. Le bon mot de passe reconnecte et
/// est gardé (F131).
async fn answer_prompt(client: &Client, reason: &str, password: &str) {
    client
        .wait("mot de passe demandé", |view| {
            prompt_reason(view) == Some(reason)
        })
        .await;
    client.until_kept("rien de gardé avant l'accord", &[]).await;
    client.send(Intent::Edit(Field::PromptPassword, password.into()));
    client.send(Intent::ConfirmPassword);
    client.wait("reconnecté", connected).await;
    client
        .until_kept("mot de passe accepté gardé", &[password])
        .await;
}

/// Ni `servers.json` ni les journaux ne contiennent les mots de passe.
fn assert_nowhere_else(clients: &[&Client], journal: &str, secrets: &[&str]) {
    assert!(!journal.is_empty(), "journal capturé");
    for client in clients {
        let list = std::fs::read_to_string(client.dir.path().join(SERVER_LIST_FILE))
            .expect("liste des serveurs");
        for secret in secrets {
            assert!(!list.contains(secret), "mot de passe dans servers.json");
        }
    }
    for secret in secrets {
        assert!(!journal.contains(secret), "mot de passe dans les journaux");
    }
}

#[cfg(unix)]
fn assert_private(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(dir.join(PASSWORD_FILE))
        .expect("fichier des mots de passe")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "lisible par le seul propriétaire");
}

/// F130, F131, F133 : Bob relance son client sans rien saisir ; l'admin
/// change le mot de passe, Bob le voit redemandé (l'ancien effacé), puis
/// le nouveau gardé.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn kept_password_survives_relaunch_and_is_replaced_after_a_change() {
    const FIRST: &str = "t35-premier-secret";
    const SECOND: &str = "t35-second-secret";
    let journal = log_capture::install();
    let (server, data, admins, alice) = protected_setup().await;
    set_password(&alice, FIRST).await;

    let bob = Client::launch(tempfile::tempdir().expect("dossier temporaire")).await;
    add_server(&bob, &server, "bob", Some(FIRST)).await;
    bob.until_kept("mot de passe saisi gardé", &[FIRST]).await;
    let (address, _) = bob.kept().remove(0);
    assert_eq!(address, format!("127.0.0.1:{}", server.local_addr().port()));
    #[cfg(unix)]
    assert_private(bob.dir.path());

    let bob = bob.relaunch().await;
    bob.wait("reconnecté sans saisie", connected).await;

    set_password(&alice, SECOND).await;
    let bob = bob.relaunch().await;
    answer_prompt(&bob, WRONG, SECOND).await;
    let bob = bob.relaunch().await;
    bob.wait("reconnecté avec le nouveau", connected).await;

    // Reconnexion automatique après une coupure : rien n'est demandé.
    let port = server.local_addr().port();
    server.shutdown().await;
    bob.wait("connexion perdue", |view| !connected(view)).await;
    let server = server_with_admins(port, data.path(), &admins).await;
    bob.wait("reconnecté sans saisie après la coupure", connected)
        .await;
    alice.wait("admin reconnectée", connected).await;

    assert_nowhere_else(
        &[&alice, &bob],
        &log_capture::text(&journal),
        &[FIRST, SECOND],
    );
    alice.app.shutdown().await;
    bob.app.shutdown().await;
    server.shutdown().await;
}

/// F132, F133 : le mot de passe gardé est effacé quand le serveur devient
/// public (annoncé en direct, ou lu dans l'instantané à la connexion),
/// quand l'admin le retire depuis son client, et quand le serveur est
/// retiré de la liste.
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
    bob.until_kept("mot de passe saisi gardé", &[FIRST]).await;

    // Devenu public pendant que Bob est connecté.
    make_public(&alice).await;
    bob.until_kept("effacé à l'annonce", &[]).await;

    // Devenu public pendant que Bob est absent : effacé à la connexion.
    set_password(&alice, SECOND).await;
    let bob = bob.relaunch().await;
    answer_prompt(&bob, MISSING, SECOND).await;
    bob.app.shutdown().await;
    make_public(&alice).await;
    let bob = Client::launch(bob.dir).await;
    bob.wait("connecté au serveur public", connected).await;
    bob.until_kept("effacé à la connexion", &[]).await;

    // Serveur retiré de la liste.
    set_password(&alice, THIRD).await;
    let bob = bob.relaunch().await;
    answer_prompt(&bob, MISSING, THIRD).await;
    let view = bob.wait("serveur listé", connected).await;
    bob.send(Intent::RemoveServer(view.servers[0].id));
    bob.send(Intent::ConfirmRemoveServer);
    bob.until_kept("effacé au retrait", &[]).await;

    let secrets = [FIRST, SECOND, THIRD];
    assert_nowhere_else(&[&alice, &bob], &log_capture::text(&journal), &secrets);
    alice.app.shutdown().await;
    bob.app.shutdown().await;
    server.shutdown().await;
}

/// F132 : le `Debug` d'une demande de connexion ne montre pas le mot de
/// passe.
#[test]
fn connect_request_debug_hides_the_password() {
    let request = disvoice_client_core::ConnectRequest {
        address: disvoice_client_core::ServerAddress::new("127.0.0.1", 7443).expect("adresse"),
        nickname: disvoice_protocol::Nickname::new("bob").expect("pseudo"),
        password: Some(disvoice_protocol::ServerPassword::new("t35-debug").expect("mot de passe")),
    };
    assert!(!format!("{request:?}").contains("t35-debug"));
}

/// Serveur protégé dès sa création, sans admin.
async fn protected_from_start(data: &Path, password: &str) -> RunningServer {
    let mut options = ServerOptions::new(common::config(free_port(), ""), data.to_path_buf());
    options.initial_password = Some(ServerPassword::new(password).expect("mot de passe"));
    disvoice_server::start(options)
        .await
        .expect("démarrage du serveur")
}

fn identity_message(view: &AppView) -> Option<&str> {
    match &view.modal {
        Some(ModalView::Settings(settings)) => match &**settings {
            SettingsView::Identity(identity) => identity.message.as_deref(),
            SettingsView::Audio(_)
            | SettingsView::Shortcuts(_)
            | SettingsView::Appearance(_)
            | SettingsView::About(_) => None,
        },
        _ => None,
    }
}

/// F130 : après l'import d'une identité (F03), les connexions refaites
/// envoient le mot de passe gardé, sans rien demander.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn kept_password_survives_an_identity_import() {
    const SECRET: &str = "t35-import";
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = protected_from_start(data.path(), SECRET).await;
    let bob = Client::launch(tempfile::tempdir().expect("dossier temporaire")).await;
    add_server(&bob, &server, "bob", Some(SECRET)).await;
    bob.until_kept("mot de passe gardé", &[SECRET]).await;

    let backup = tempfile::tempdir().expect("dossier temporaire");
    let file = backup.path().join("identite.json");
    bob.send(Intent::OpenSettings);
    bob.send(Intent::ShowSettingsTab(SettingsTab::Identity));
    bob.send(Intent::PathChosen(file.clone()));
    bob.send(Intent::ExportIdentity);
    bob.wait("identité exportée", |view| {
        identity_message(view).is_some_and(|text| text.contains("exportée"))
    })
    .await;
    bob.send(Intent::Edit(
        Field::IdentityPath,
        file.display().to_string(),
    ));
    bob.send(Intent::ImportIdentity);
    bob.send(Intent::ConfirmImport);
    bob.wait("identité importée", |view| {
        identity_message(view).is_some_and(|text| text.contains("importée"))
    })
    .await;
    bob.send(Intent::Cancel);
    bob.wait("reconnecté sans saisie", connected).await;
    assert_eq!(bob.kept().len(), 1);
    bob.app.shutdown().await;
    server.shutdown().await;
}

/// Un `passwords.json` illisible n'empêche pas le lancement : le mot de
/// passe est redemandé, puis gardé dans un fichier de nouveau lisible.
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
    list.save(dir.path()).expect("liste des serveurs");
    std::fs::write(dir.path().join(PASSWORD_FILE), "{pas du json").expect("fichier abîmé");

    let bob = Client::launch(dir).await;
    answer_prompt(&bob, MISSING, SECRET).await;
    bob.app.shutdown().await;
    server.shutdown().await;
}
