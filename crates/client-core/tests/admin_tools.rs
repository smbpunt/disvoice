//! Moteur d'outils d'administration (F85 à F90) contre un vrai serveur, sur
//! la vraie connexion ([`ManagerLink`]) : chaque outil, refus des
//! suppressions sans `allow_deletions`, révision périmée, identité non
//! admin refusée et expliquée.

use std::sync::Arc;
use std::time::Duration;

use disvoice_client_core::admin_tools::{ManagerLink, ToolReply, call_tool};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ManagerOptions, ServerAddress, ServerId,
    ServerManager, connect,
};
use disvoice_protocol::{DisconnectReason, Nickname, PublicKey, ServerMessage};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use serde_json::{Value, json};
use tempfile::TempDir;

const WAIT: Duration = Duration::from_secs(10);

/// Une identité et son dossier (serveurs connus).
struct Client {
    dir: TempDir,
    identity: Arc<Identity>,
}

impl Client {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
        Self {
            dir,
            identity: Arc::new(identity),
        }
    }

    fn key(&self) -> PublicKey {
        self.identity.public_key()
    }

    fn request(&self, server: &RunningServer, nickname: &str) -> ConnectRequest {
        let addr = server.local_addr();
        ConnectRequest {
            address: ServerAddress::new(&addr.ip().to_string(), addr.port()).unwrap(),
            nickname: Nickname::new(nickname).unwrap(),
            password: None,
        }
    }

    /// Connexion simple, pour un membre.
    async fn connect(&self, server: &RunningServer, nickname: &str) -> Connection {
        let mut known = KnownServers::load(self.dir.path()).unwrap();
        connect(&self.request(server, nickname), &self.identity, &mut known)
            .await
            .unwrap()
    }

    /// Gestionnaire connecté à `server`, comme le MCP et le bot.
    fn manager(&self, server: &RunningServer, nickname: &str) -> (ServerManager, ServerId) {
        let known = KnownServers::load(self.dir.path()).unwrap();
        let identity = Arc::clone(&self.identity);
        let (mut manager, _voice) = ServerManager::new(identity, known, ManagerOptions::default());
        let id = manager.add_server(self.request(server, nickname)).unwrap();
        (manager, id)
    }
}

/// Serveur dont `admin` est admin, avec un canal texte.
async fn server(data: &TempDir, admin: &Client) -> RunningServer {
    let config = Config::from_toml(&format!(
        "name = \"Test\"\nmax_users = 10\ndefault_bitrate_kbps = 64\nadmins = [\"{}\"]\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
        admin.key().to_hex()
    ))
    .unwrap();
    start(ServerOptions::new(config, data.path().to_path_buf()))
        .await
        .unwrap()
}

/// TOML voulu : `channels` est la suite des blocs `[[channels]]`.
fn target(admin: &Client, channels: &str) -> String {
    format!(
        "config_version = 2\nname = \"Test\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         admins = [\"{}\"]\n[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\n\
         audio_port = 0\n{channels}",
        admin.key().to_hex()
    )
}

fn channel(id: Option<u64>, name: &str) -> String {
    let id = id.map_or(String::new(), |id| format!("id = {id}\n"));
    format!("[[channels]]\n{id}name = \"{name}\"\ntype = \"text\"\n")
}

async fn tool(link: &mut ManagerLink<'_>, name: &str, arguments: Value) -> ToolReply {
    tokio::time::timeout(WAIT, call_tool(link, name, arguments))
        .await
        .unwrap()
}

/// Révision lue dans la réponse de `read_config`, comme le ferait un LLM.
async fn read_revision(link: &mut ManagerLink<'_>) -> String {
    let reply = tool(link, "read_config", json!({})).await;
    assert!(!reply.is_refused(), "{}", reply.text());
    let line = reply.text().lines().next().unwrap();
    line.strip_prefix("Révision : ").unwrap().to_owned()
}

async fn disconnection(connection: &mut Connection) -> DisconnectReason {
    loop {
        let message = tokio::time::timeout(WAIT, connection.next_message())
            .await
            .unwrap()
            .unwrap();
        if let ServerMessage::Disconnected { reason } = message {
            return reason;
        }
    }
}

/// F87 à F89 : lire, planifier (sans rien modifier) puis appliquer.
#[tokio::test]
async fn configuration_tools_read_plan_and_apply() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = server(&data, &admin).await;
    let (mut manager, id) = admin.manager(&server, "mcp");
    let mut link = ManagerLink::new(&mut manager, id, admin.key());

    let reply = tool(&mut link, "read_config", json!({})).await;
    assert!(
        reply.text().contains("name = \"accueil\""),
        "{}",
        reply.text()
    );
    let base = read_revision(&mut link).await;
    let wanted = target(
        &admin,
        &(channel(Some(1), "accueil") + &channel(None, "jeux")),
    );
    let arguments = json!({ "toml": wanted, "base_revision": base });
    let plan = tool(&mut link, "plan_config", arguments.clone()).await;
    assert!(plan.text().contains("[création]"), "{}", plan.text());
    assert_eq!(
        read_revision(&mut link).await,
        base,
        "le plan ne modifie rien"
    );

    let applied = tool(&mut link, "apply_config", arguments).await;
    assert!(
        applied.text().starts_with("Configuration appliquée"),
        "{}",
        applied.text()
    );
    let reply = tool(&mut link, "read_config", json!({})).await;
    assert!(reply.text().contains("name = \"jeux\""));
    assert_ne!(read_revision(&mut link).await, base);
    server.shutdown().await;
}

/// F89 : sans `allow_deletions`, rien n'est supprimé et le refus est
/// expliqué ; avec, la suppression a lieu.
#[tokio::test]
async fn deletions_are_refused_without_allow() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = server(&data, &admin).await;
    let (mut manager, id) = admin.manager(&server, "mcp");
    let mut link = ManagerLink::new(&mut manager, id, admin.key());

    let base = read_revision(&mut link).await;
    let arguments = json!({ "toml": target(&admin, ""), "base_revision": base });
    let plan = tool(&mut link, "plan_config", arguments.clone()).await;
    assert!(plan.text().contains("supprime #accueil"), "{}", plan.text());
    assert!(plan.text().contains("allow_deletions"));
    let refused = tool(&mut link, "apply_config", arguments.clone()).await;
    assert!(refused.is_refused());
    assert!(
        refused.text().contains("Rien n'a été appliqué"),
        "{}",
        refused.text()
    );
    assert_eq!(read_revision(&mut link).await, base);

    let mut allowed = arguments;
    allowed["allow_deletions"] = json!(true);
    let applied = tool(&mut link, "apply_config", allowed).await;
    assert!(
        applied.text().contains("[suppression]"),
        "{}",
        applied.text()
    );
    server.shutdown().await;
}

/// F89 : une révision périmée est refusée, avec la marche à suivre.
#[tokio::test]
async fn stale_revision_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = server(&data, &admin).await;
    let (mut manager, id) = admin.manager(&server, "mcp");
    let mut link = ManagerLink::new(&mut manager, id, admin.key());

    let stale = read_revision(&mut link).await;
    let first = target(&admin, &(channel(Some(1), "accueil") + &channel(None, "a")));
    let applied = tool(
        &mut link,
        "apply_config",
        json!({ "toml": first, "base_revision": stale }),
    )
    .await;
    assert!(!applied.is_refused(), "{}", applied.text());
    let second = target(&admin, &(channel(Some(1), "accueil") + &channel(None, "b")));
    let refused = tool(
        &mut link,
        "apply_config",
        json!({ "toml": second, "base_revision": stale }),
    )
    .await;
    assert!(refused.is_refused());
    assert!(
        refused.text().contains("Relire avec read_config"),
        "{}",
        refused.text()
    );
    server.shutdown().await;
}

/// Lit les événements du gestionnaire, comme la boucle du MCP entre deux
/// appels d'outils, jusqu'à voir `user` dans l'état du serveur `id`.
async fn wait_online(manager: &mut ServerManager, id: ServerId, user: u64) {
    let deadline = tokio::time::Instant::now() + WAIT;
    let online = |manager: &ServerManager| {
        manager.state(id).is_some_and(|state| {
            state
                .users()
                .iter()
                .any(|known| known.user_id.get() == user)
        })
    };
    while !online(manager) {
        tokio::time::timeout_at(deadline, manager.next_event())
            .await
            .expect("arrivée du membre attendue")
            .unwrap();
    }
}

/// F90 : lister les connectés, expulser, bannir et débannir.
#[tokio::test]
async fn moderation_tools_act_on_users() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = server(&data, &admin).await;
    let (mut manager, id) = admin.manager(&server, "mcp");
    let member = Client::new();
    let mut connection = member.connect(&server, "membre").await;
    let user = connection.welcome().user_id.get();
    // L'arrivée du membre est un événement : la liste la montre une fois
    // l'événement lu, pas forcément dès le retour de `connect`.
    wait_online(&mut manager, id, user).await;
    let mut link = ManagerLink::new(&mut manager, id, admin.key());

    let users = tool(&mut link, "list_users", json!({})).await;
    assert!(
        users
            .text()
            .contains(&format!("user_id {user} : membre (membre)")),
        "{}",
        users.text()
    );
    assert!(users.text().contains("mcp (admin, cette session)"));

    let kicked = tool(&mut link, "kick", json!({ "user_id": user })).await;
    assert!(!kicked.is_refused(), "{}", kicked.text());
    assert_eq!(
        disconnection(&mut connection).await,
        DisconnectReason::Kicked
    );
    let gone = tool(&mut link, "kick", json!({ "user_id": user })).await;
    assert!(gone.text().contains("pas connecté"), "{}", gone.text());

    let mut connection = member.connect(&server, "membre").await;
    let banned = tool(
        &mut link,
        "ban",
        json!({ "user_id": user, "duration_seconds": 3600 }),
    )
    .await;
    assert!(!banned.is_refused(), "{}", banned.text());
    assert!(matches!(
        disconnection(&mut connection).await,
        DisconnectReason::Banned { .. }
    ));
    let key = member.key().to_hex();
    let unbanned = tool(&mut link, "unban", json!({ "public_key": key })).await;
    assert!(!unbanned.is_refused(), "{}", unbanned.text());
    member.connect(&server, "membre").await;
    let again = tool(&mut link, "unban", json!({ "public_key": key })).await;
    assert!(again.text().contains("pas bannie"), "{}", again.text());
    server.shutdown().await;
}

/// F85 : une identité non admin est refusée par le serveur, outil par
/// outil, et le refus dit quelle clé déclarer admin.
#[tokio::test]
async fn non_admin_identity_is_refused_and_told_why() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = server(&data, &admin).await;
    let intruder = Client::new();
    let (mut manager, id) = intruder.manager(&server, "intrus");
    let mut link = ManagerLink::new(&mut manager, id, intruder.key());

    let expected = format!("admins = [\"{}\"]", intruder.key().to_hex());
    let revision = "00".repeat(32);
    let calls = [
        ("read_config", json!({})),
        ("list_users", json!({})),
        (
            "plan_config",
            json!({ "toml": target(&admin, ""), "base_revision": revision }),
        ),
        (
            "apply_config",
            json!({ "toml": target(&admin, ""), "base_revision": revision }),
        ),
        ("kick", json!({ "user_id": 1 })),
        ("ban", json!({ "user_id": 1 })),
        ("unban", json!({ "public_key": admin.key().to_hex() })),
    ];
    for (name, arguments) in calls {
        let reply = tool(&mut link, name, arguments).await;
        assert!(reply.is_refused(), "{name} : {}", reply.text());
        assert!(
            reply.text().contains("n'est pas admin"),
            "{name} : {}",
            reply.text()
        );
        assert!(reply.text().contains(&expected), "{name}");
    }
    server.shutdown().await;
}
