//! Le binaire `disvoice-mcp` contre un vrai serveur : `init` crée
//! l'identité et épingle l'empreinte (F86), `serve` parle MCP par ses
//! tubes (`initialize`, `tools/list`, `tools/call`) et ne met que du
//! JSON-RPC sur sa sortie standard (F85, F87, F89, F90).

use std::path::Path;
use std::process::{Output, Stdio};
use std::time::Duration;

use disvoice_client_core::{Identity, KnownServers, ServerAddress};
use disvoice_protocol::{PROTOCOL_VERSION, PublicKey};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

const WAIT: Duration = Duration::from_secs(20);

const BINARY: &str = env!("CARGO_BIN_EXE_disvoice-mcp");

/// Serveur avec un canal texte ; `admin` est admin s'il est donné.
async fn server(data: &TempDir, admin: Option<PublicKey>) -> RunningServer {
    let admins = admin.map_or(String::new(), |key| format!("admins = [\"{key}\"]\n"));
    let config = Config::from_toml(&format!(
        "name = \"Test\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n{admins}\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n"
    ))
    .unwrap();
    start(ServerOptions::new(config, data.path().to_path_buf()))
        .await
        .unwrap()
}

fn address(server: &RunningServer) -> String {
    server.local_addr().to_string()
}

async fn init(dir: &Path, server: &RunningServer) -> Output {
    let run = Command::new(BINARY)
        .args(["init", &address(server), "--data-dir"])
        .arg(dir)
        .env_remove("DISVOICE_SERVER_PASSWORD")
        .output();
    tokio::time::timeout(WAIT, run).await.unwrap().unwrap()
}

/// F86 : `init` crée l'identité dans son dossier, épingle le certificat
/// du serveur et affiche la clé et la ligne `admins` à ajouter.
#[tokio::test]
async fn init_creates_the_identity_and_pins_the_certificate() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data, None).await;
    let dir = tempfile::tempdir().unwrap();
    let output = init(dir.path(), &server).await;
    assert!(output.status.success(), "{output:?}");

    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let key = identity.public_key();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Identité du MCP créée"), "{stdout}");
    assert!(
        stdout.contains(&format!("admins = [\"{key}\"]")),
        "{stdout}"
    );
    let known = KnownServers::load(dir.path()).unwrap();
    let addr = server.local_addr();
    let address = ServerAddress::new(&addr.ip().to_string(), addr.port()).unwrap();
    let pinned = known.pinned(&address).expect("empreinte épinglée");
    assert_eq!(pinned.to_string(), server.certificate_fingerprint());
    assert!(stdout.contains(server.certificate_fingerprint()));

    // Relancé, il garde la même identité.
    let again = init(dir.path(), &server).await;
    let stdout = String::from_utf8(again.stdout).unwrap();
    assert!(stdout.contains("déjà présente"), "{stdout}");
    assert!(stdout.contains(&key.to_hex()));
    server.shutdown().await;
}

/// Sans `init`, `serve` refuse de démarrer et dit quoi faire.
#[tokio::test]
async fn serve_requires_init() {
    let dir = tempfile::tempdir().unwrap();
    let run = Command::new(BINARY)
        .args(["serve", "127.0.0.1:1", "--data-dir"])
        .arg(dir.path())
        .stdin(Stdio::null())
        .output();
    let output = tokio::time::timeout(WAIT, run).await.unwrap().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty(), "rien sur la sortie standard");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("disvoice-mcp init"), "{stderr}");
}

/// Client MCP minimal : une requête JSON-RPC par ligne.
struct Mcp {
    child: Child,
    stdin: ChildStdin,
    stdout: Lines<BufReader<ChildStdout>>,
}

impl Mcp {
    fn spawn(dir: &Path, server: &RunningServer) -> Self {
        let mut child = Command::new(BINARY)
            .args(["serve", &address(server), "--data-dir"])
            .arg(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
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

    async fn send(&mut self, message: Value) {
        let line = format!("{message}\n");
        self.stdin.write_all(line.as_bytes()).await.unwrap();
        self.stdin.flush().await.unwrap();
    }

    /// Envoie une requête et rend son résultat ; toute ligne lue doit
    /// être du JSON-RPC.
    async fn request(&mut self, id: u64, method: &str, params: Value) -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.send(request).await;
        loop {
            let line = tokio::time::timeout(WAIT, self.stdout.next_line())
                .await
                .unwrap()
                .unwrap()
                .expect("réponse attendue");
            let message: Value = serde_json::from_str(&line).expect("ligne JSON-RPC");
            assert_eq!(message["jsonrpc"], "2.0", "{line}");
            if message["id"] == json!(id) {
                assert!(message.get("error").is_none(), "{line}");
                return message["result"].clone();
            }
        }
    }

    async fn call(&mut self, id: u64, name: &str, arguments: Value) -> (bool, String) {
        let params = json!({ "name": name, "arguments": arguments });
        let result = self.request(id, "tools/call", params).await;
        let text = result["content"][0]["text"].as_str().unwrap().to_owned();
        (result["isError"] == json!(true), text)
    }
}

/// T59 : le MCP parle la version 5 du protocole. Le serveur refuse toute
/// autre version (`unsupported_version`, `crates/server/tests/handshake.rs`) :
/// une session admin ouverte par le MCP prouve la poignée de main en 5.
#[tokio::test]
async fn serve_connects_in_protocol_version_five() {
    assert_eq!(PROTOCOL_VERSION, 5);
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let data = tempfile::tempdir().unwrap();
    let server = server(&data, Some(identity.public_key())).await;
    assert!(init(dir.path(), &server).await.status.success());
    let mut mcp = Mcp::spawn(dir.path(), &server);
    let client = json!({ "name": "test", "version": "1.0" });
    let params =
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": client });
    mcp.request(1, "initialize", params).await;
    mcp.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .await;
    let (refused, users) = mcp.call(2, "list_users", json!({})).await;
    assert!(!refused, "{users}");
    assert!(
        users.contains("disvoice-mcp (admin, cette session)"),
        "{users}"
    );
    drop(mcp.stdin);
    let status = tokio::time::timeout(WAIT, mcp.child.wait()).await.unwrap();
    assert!(status.unwrap().success());
    server.shutdown().await;
}

/// F85, F87, F89, F90 : initialisation, liste des outils et appels par les
/// tubes, contre un vrai serveur ; fin propre à la fermeture de l'entrée.
#[tokio::test]
async fn serve_speaks_mcp_over_stdio() {
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let data = tempfile::tempdir().unwrap();
    let server = server(&data, Some(identity.public_key())).await;
    assert!(init(dir.path(), &server).await.status.success());
    let mut mcp = Mcp::spawn(dir.path(), &server);

    let client = json!({ "name": "test", "version": "1.0" });
    let params =
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": client });
    let initialized = mcp.request(1, "initialize", params).await;
    assert_eq!(initialized["serverInfo"]["name"], "disvoice-mcp");
    assert!(initialized["capabilities"]["tools"].is_object());
    mcp.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .await;

    let listed = mcp.request(2, "tools/list", json!({})).await;
    let names: Vec<&str> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    let expected = [
        "read_config",
        "plan_config",
        "apply_config",
        "list_users",
        "kick",
        "ban",
        "unban",
    ];
    assert_eq!(names, expected);
    assert_eq!(listed["tools"][2]["inputSchema"]["type"], "object");

    let (refused, config) = mcp.call(3, "read_config", json!({})).await;
    assert!(!refused, "{config}");
    assert!(config.contains("name = \"accueil\""), "{config}");
    let revision = config
        .lines()
        .next()
        .unwrap()
        .trim_start_matches("Révision : ");

    let (_, users) = mcp.call(4, "list_users", json!({})).await;
    assert!(
        users.contains("disvoice-mcp (admin, cette session)"),
        "{users}"
    );

    // Le TOML suit la ligne vide ; sans ses canaux, il les supprime.
    let (_, toml) = config.split_once("\n\n").unwrap();
    let without_channels: String = toml
        .lines()
        .take_while(|line| line.trim() != "[[channels]]")
        .map(|line| format!("{line}\n"))
        .collect();
    let arguments = json!({ "toml": without_channels, "base_revision": revision });
    let (refused, text) = mcp.call(5, "apply_config", arguments).await;
    assert!(refused, "{text}");
    assert!(text.contains("allow_deletions"), "{text}");

    drop(mcp.stdin);
    let status = tokio::time::timeout(WAIT, mcp.child.wait()).await.unwrap();
    assert!(status.unwrap().success());
    server.shutdown().await;
}
