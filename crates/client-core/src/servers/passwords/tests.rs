//! Mots de passe gardés, côté gestionnaire : traduction des événements,
//! puis gestionnaire contre un vrai serveur.

use disvoice_protocol::ServerAccess;

use super::*;

fn stopped(reason: StopReason) -> LinkEvent {
    LinkEvent::Status(ConnectionStatus::Stopped(reason))
}

/// F131 : seul un refus pour le mot de passe l'efface ; une autre
/// coupure le garde.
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

/// F132, F133 : accès annoncé par le serveur et changement accepté de
/// ce client.
#[test]
fn access_changes_and_own_changes_are_followed() {
    let public = LinkEvent::Message(ServerMessage::ServerAccessChanged {
        access: ServerAccess::Public,
    });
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

/// Gestionnaire contre un vrai serveur protégé.
mod live {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use disvoice_protocol::{Nickname, ServerPassword};
    use disvoice_server::{Config, RunningServer, ServerOptions, start};
    use tempfile::TempDir;

    use crate::address::ServerAddress;
    use crate::connection::ConnectRequest;
    use crate::identity::Identity;
    use crate::known_servers::KnownServers;
    use crate::passwords::{PASSWORD_FILE, PasswordEvent, SavedPasswords};
    use crate::servers::{
        ManagerOptions, ReconnectPolicy, ServerEventKind, ServerId, ServerManager,
    };

    const WAIT: Duration = Duration::from_secs(30);

    /// Serveur protégé par `password` à sa création ; `admins` est la
    /// ligne `admins = […]` du fichier, ou rien.
    pub(super) async fn protected_server(
        data: &Path,
        port: u16,
        admins: &str,
        password: &str,
    ) -> RunningServer {
        let config = Config::from_toml(&format!(
            "name = \"Chez nous\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n{admins}\n\
             [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = {port}\naudio_port = 0\n\
             [[channels]]\nname = \"accueil\"\ntype = \"text\"\n"
        ))
        .expect("configuration de test valide");
        let mut options = ServerOptions::new(config, data.to_path_buf());
        options.initial_password = Some(ServerPassword::new(password).expect("mot de passe"));
        start(options).await.expect("démarrage du serveur")
    }

    pub(super) fn free_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("port libre");
        listener.local_addr().expect("adresse").port()
    }

    /// Utilisateur : gestionnaire qui garde ses mots de passe dans son
    /// dossier.
    pub(super) struct Member {
        pub(super) manager: ServerManager,
        pub(super) dir: TempDir,
    }

    impl Member {
        /// Identité créée tout de suite (pour la ligne des admins), rien
        /// de gardé.
        pub(super) fn new() -> (Self, String) {
            let dir = tempfile::tempdir().expect("dossier temporaire");
            let (identity, _) = Identity::load_or_create(dir.path()).expect("identité");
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

        /// Garde ce mot de passe comme s'il avait déjà été accepté.
        pub(super) fn keep(&mut self, address: &ServerAddress, password: &str) {
            let mut saved = SavedPasswords::empty(self.dir.path());
            let password = ServerPassword::new(password).expect("mot de passe");
            saved.apply(address, PasswordEvent::Changed(Some(&password)));
            self.manager.keep_passwords(saved);
        }

        /// Ajoute le serveur sans mot de passe saisi.
        pub(super) fn add(&mut self, address: &ServerAddress, nickname: &str) -> ServerId {
            let request = ConnectRequest {
                address: address.clone(),
                nickname: Nickname::new(nickname).expect("pseudo"),
                password: None,
            };
            self.manager.add_server(request).expect("serveur ajouté")
        }

        /// Lit les événements jusqu'à celui qui vérifie `done`.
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

        /// Lit les événements comme le moteur de l'application : dans un
        /// `select!` dont une autre branche, prête à chaque tour, abandonne
        /// souvent la lecture en cours.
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

        /// Mots de passe du fichier.
        pub(super) fn file(&self) -> String {
            std::fs::read_to_string(self.dir.path().join(PASSWORD_FILE)).unwrap_or_default()
        }

        /// Attend que le fichier vérifie `done`.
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

/// Lecture abandonnée par le moteur pendant que le mot de passe refusé est
/// effacé : l'événement n'est pas perdu (F131), et le fichier est écrit.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refusal_survives_an_interrupted_read() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = protected_server(data.path(), free_port(), "", "t35-bon").await;
    let address = ServerAddress::new("127.0.0.1", server.local_addr().port()).expect("adresse");
    let (mut bob, _) = Member::new();
    bob.keep(&address, "t35-ancien");
    bob.add(&address, "bob");
    bob.until_interrupted("refus livré", |kind| {
        refused(kind, &ErrorCode::WrongPassword)
    })
    .await;
    bob.until_file("ancien effacé", |text| !text.contains("t35-ancien"))
        .await;
    server.shutdown().await;
}

fn access_changed(kind: &ServerEventKind, expected: ServerAccess) -> bool {
    matches!(
        kind,
        ServerEventKind::Message(ServerMessage::ServerAccessChanged { access }) if *access == expected
    )
}

fn set_password(password: Option<&str>) -> ClientMessage {
    ClientMessage::SetServerPassword {
        password: password.map(|text| ServerPassword::new(text).expect("mot de passe")),
    }
}

/// Mot de passe envoyé par la connexion à ce serveur.
fn sent(member: &Member, server: ServerId) -> Option<String> {
    let entry = member.manager.servers.get(&server).expect("serveur ajouté");
    entry
        .request
        .password
        .as_ref()
        .map(|password| password.as_str().to_owned())
}

/// F133 : un `set_server_password` refusé (membre sans droit) ne change ni
/// le fichier ni le mot de passe envoyé.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_password_change_keeps_everything() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = protected_server(data.path(), free_port(), "", "t35-membre").await;
    let address = ServerAddress::new("127.0.0.1", server.local_addr().port()).expect("adresse");
    let (mut bob, _) = Member::new();
    bob.keep(&address, "t35-membre");
    let id = bob.add(&address, "bob");
    bob.until("connecté", |kind| {
        matches!(kind, ServerEventKind::Synchronized)
    })
    .await;
    let refused = bob
        .manager
        .request(id, set_password(Some("t35-pirate")))
        .await;
    assert!(refused.is_err(), "un membre ne change pas le mot de passe");
    assert_eq!(sent(&bob, id).as_deref(), Some("t35-membre"));
    assert!(bob.file().is_empty(), "rien de réécrit");
    server.shutdown().await;
}

/// F132 : gardé, puis serveur rendu public, puis reprotégé : le mot de
/// passe effacé n'est plus envoyé, ni par le gestionnaire ni par la
/// connexion qui se reconnecte seule ; le serveur le dit « protégé », pas
/// « incorrect ».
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
        .until("admin connectée", |kind| {
            matches!(kind, ServerEventKind::Synchronized)
        })
        .await;
    let (mut bob, _) = Member::new();
    bob.keep(&address, "t35-p1");
    let id = bob.add(&address, "bob");
    bob.until("connecté", |kind| {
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
    bob.until_file("effacé", |text| !text.contains("t35-p1"))
        .await;
    alice
        .manager
        .request(admin, set_password(Some("t35-p2")))
        .await
        .expect("reprotégé");
    bob.until("reprotégé", |kind| {
        access_changed(kind, ServerAccess::PasswordProtected)
    })
    .await;

    // La connexion se reconnecte seule, sans le mot de passe effacé.
    server.shutdown().await;
    let server = protected_server(data.path(), port, &admins, "inutilisé").await;
    bob.until("redemandé comme absent", |kind| {
        refused(kind, &ErrorCode::PasswordRequired)
    })
    .await;
    server.shutdown().await;
}
