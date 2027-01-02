//! T289: the MCP and a server of another version (F622, F623). Stopped by the
//! versions, `init`, the answers of the tools and the logs say which side to
//! update; an action the server does not know has words of its own.

#[path = "../../client-core/tests/other_version/mod.rs"]
mod other_version;
#[path = "../../server/tests/raw_common/mod.rs"]
mod raw_common;
#[path = "../../client-core/tests/relay/mod.rs"]
mod relay;
mod support;

use std::path::Path;
use std::process::Stdio;

use disvoice_client_core::{Identity, KnownServers, ServerAddress};
use other_version::{NEW, OLD, OtherVersion, too_old_for_it};
use relay::{Relay, same};
use serde_json::json;
use support::{Mcp, WAIT, init_at, server};
use tokio::io::{AsyncBufReadExt, BufReader};

/// What is said about a server too old, then about a program too old for it.
const SIDES: [(u32, &str); 2] = [
    (OLD, "demander à son admin de le mettre à jour"),
    (NEW, "mettre ce programme à jour"),
];

/// The identity and the certificate of this server, as `init` leaves them.
fn pinned(dir: &Path, server: &OtherVersion) {
    Identity::load_or_create(dir).unwrap();
    let mut known = KnownServers::load(dir).unwrap();
    let address = ServerAddress::new("127.0.0.1", server.address.port()).unwrap();
    known.trust(&address, server.fingerprint);
    known.save().unwrap();
}

#[tokio::test]
async fn init_says_which_side_to_update() {
    for (version, words) in SIDES {
        let server = OtherVersion::start(version, &[&too_old_for_it()]).await;
        let dir = tempfile::tempdir().unwrap();
        let output = init_at(dir.path(), &server.address.to_string()).await;
        assert!(!output.status.success());
        let said = String::from_utf8(output.stderr).unwrap();
        assert!(said.contains(words), "{version}: {said}");
        assert!(!said.contains("mot de passe"), "{version}: {said}");
    }
}

#[tokio::test]
async fn serve_says_which_side_to_update() {
    for (version, words) in SIDES {
        let server = OtherVersion::start(version, &[&too_old_for_it()]).await;
        let dir = tempfile::tempdir().unwrap();
        pinned(dir.path(), &server);
        let address = server.address.to_string();
        let mut mcp = Mcp::spawn_at(dir.path(), &address, Stdio::piped());
        let mut logs = BufReader::new(mcp.child.stderr.take().unwrap()).lines();
        mcp.initialize().await;
        let (refused, said) = mcp.call(2, "list_users", json!({})).await;
        assert!(refused && said.contains(words), "{version}: {said}");
        let logged = async {
            while let Some(line) = logs.next_line().await.unwrap() {
                if line.contains("server connection stopped") {
                    return line;
                }
            }
            panic!("{version}: not logged");
        };
        let line = tokio::time::timeout(WAIT, logged).await.unwrap();
        assert!(line.contains(words), "{version}: {line}");
    }
}

/// F622: the server answers that it does not know what the tool asks; the
/// connection stays, and the next tool works.
#[tokio::test]
async fn a_request_the_server_does_not_know_is_said() {
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let data = tempfile::tempdir().unwrap();
    let server = server(&data, Some(identity.public_key())).await;
    let renamed = |frame: &str| Some(frame.replace("\"get_config\"", "\"get_hologram\""));
    let port = server.local_addr().port();
    let relay = Relay::start((data.path(), port), same, renamed).await;
    let address = format!("127.0.0.1:{}", relay.port);
    assert!(init_at(dir.path(), &address).await.status.success());
    let mut mcp = Mcp::spawn_at(dir.path(), &address, Stdio::null());
    mcp.initialize().await;
    let (refused, said) = mcp.call(2, "read_config", json!({})).await;
    assert!(refused, "{said}");
    assert!(
        said.contains("ne connaît pas cette action : il doit être mis à jour"),
        "{said}"
    );
    let (refused, users) = mcp.call(3, "list_users", json!({})).await;
    assert!(!refused, "{users}");
    assert_eq!(relay.connections(), 2, "`init`, then `serve`, never cut");
    server.shutdown().await;
}
