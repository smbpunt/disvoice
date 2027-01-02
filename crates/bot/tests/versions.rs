//! T289: the bot and a server of another version (F623). Stopped by the
//! versions, `init` and the running bot say which side to update, in the error
//! that ends them, which the program prints.

#[path = "../../client-core/tests/other_version/mod.rs"]
mod other_version;
mod support;

use std::time::Duration;

use disvoice_bot::llm::scripted::ScriptedProvider;
use disvoice_bot::{BotSetup, init, run};
use disvoice_client_core::{ConnectRequest, Identity, KnownServers, ServerAddress};
use disvoice_protocol::{ChannelId, Nickname};
use other_version::{NEW, OLD, OtherVersion, too_old_for_it};
use support::{BOT_NICKNAME, WAIT, limits};

/// What is said about a server too old, then about a program too old for it.
const SIDES: [(u32, &str); 2] = [
    (OLD, "demander à son admin de le mettre à jour"),
    (NEW, "mettre ce programme à jour"),
];

fn request(server: &OtherVersion) -> ConnectRequest {
    ConnectRequest {
        address: ServerAddress::new("127.0.0.1", server.address.port()).unwrap(),
        nickname: Nickname::new(BOT_NICKNAME).unwrap(),
        password: None,
    }
}

#[tokio::test]
async fn init_says_which_side_to_update() {
    for (version, words) in SIDES {
        let server = OtherVersion::start(version, &[&too_old_for_it()]).await;
        let dir = tempfile::tempdir().unwrap();
        let request = request(&server);
        // `init` runs on a runtime of its own.
        let trial = tokio::task::spawn_blocking(move || init(dir.path(), &request));
        let error = tokio::time::timeout(WAIT, trial).await.unwrap().unwrap();
        let said = format!("{:#}", error.unwrap_err());
        assert!(said.contains(words), "{version}: {said}");
        assert!(!said.contains("mot de passe"), "{version}: {said}");
    }
}

#[tokio::test]
async fn the_running_bot_says_which_side_to_update() {
    for (version, words) in SIDES {
        let server = OtherVersion::start(version, &[&too_old_for_it()]).await;
        let dir = tempfile::tempdir().unwrap();
        let mut known = KnownServers::load(dir.path()).unwrap();
        let request = request(&server);
        known.trust(&request.address, server.fingerprint);
        let setup = BotSetup {
            identity: Identity::generate().unwrap(),
            known,
            request,
            channel: ChannelId::new(1).unwrap(),
            limits: limits(10, Duration::from_secs(60)),
            api_key: None,
        };
        let (provider, _scenario) = ScriptedProvider::new();
        let running = run(setup, provider, std::future::pending());
        let stopped = tokio::time::timeout(WAIT, running).await.unwrap();
        let said = format!("{:#}", stopped.unwrap_err());
        assert!(said.contains(words), "{version}: {said}");
    }
}
