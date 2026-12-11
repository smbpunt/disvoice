//! The library in the storage, against a real server (F252, F255, F258,
//! F259): its own line of `fetch_storage`, counted in the total quota and
//! in no member's; it keeps its GIFs when the message they came from
//! leaves, by hand or by retention; its state in the configuration file.

mod common;
mod files_common;
mod gifs_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use disvoice_protocol::{
    ClientMessage, ConfigText, DeletionPolicy, ErrorCode, GifLibraryState, QuotaScope, Retention,
    ServerMessage,
};
use files_common::{Session, file, get};
use gifs_common::{THUMBNAIL, gif_bytes, gif_named, import, post_gif, set_library};
use storage_common::{DAY, fetch, messages_until, quotas, set_limits, set_retention, start_server};

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

fn reached(scope: QuotaScope) -> Result<(), ErrorCode> {
    Err(ErrorCode::StorageQuotaReached { scope })
}

/// F255, F259: the library has its line; its bytes count in the total
/// quota, just at and one byte above.
#[tokio::test]
async fn the_library_counts_in_the_total_quota() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let bytes = gif_bytes("0123456789");
    assert_eq!(import(&mut admin, address, "chat", &bytes).await, Ok(()));
    let held = (bytes.len() + THUMBNAIL.len()) as u64;
    let report = fetch(&mut admin).await.unwrap();
    assert_eq!((report.gif_library_bytes, report.files_bytes), (held, held));
    set_limits(&mut admin, quotas(Some(held), None))
        .await
        .unwrap();
    let full = alice.begin(general, file("a", 1)).await.map(|_| ());
    assert_eq!(full, reached(QuotaScope::Server));
    set_limits(&mut admin, quotas(Some(held + 1), None))
        .await
        .unwrap();
    assert!(alice.begin(general, file("a", 1)).await.is_ok());
    server.shutdown().await;
}

/// F249, F259: a GIF that entered the library from a member's message
/// counts for her while the message lives, no longer once it is deleted,
/// though the library keeps it.
#[tokio::test]
async fn the_library_counts_for_no_member() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let bytes = gif_bytes("0123456789");
    let size = bytes.len() as u64;
    set_limits(&mut admin, quotas(None, Some(size)))
        .await
        .unwrap();
    let sent = post_gif(&mut alice, address, general, "chat.gif", &bytes).await;
    let over = alice.begin(general, file("a", 1)).await.map(|_| ());
    assert_eq!(over, reached(QuotaScope::Member));
    let delete = ClientMessage::DeleteMessage {
        message_id: sent.id,
    };
    assert_eq!(alice.ask(delete).await.0, Ok(()));
    assert!(alice.begin(general, file("a", size)).await.is_ok());
    let report = fetch(&mut admin).await.unwrap();
    assert_eq!(report.gif_library_bytes, size + THUMBNAIL.len() as u64);
    server.shutdown().await;
}

/// F249, F258: the GIF stays in the library, served and sendable, when the
/// message it came from is deleted or taken by the retention.
#[tokio::test]
async fn the_library_outlives_the_messages_it_came_from() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let (deleted, kept) = (gif_bytes("supprimé"), gif_bytes("expiré"));
    let first = post_gif(&mut alice, address, general, "supprimé.gif", &deleted).await;
    post_gif(&mut alice, address, general, "expiré.gif", &kept).await;
    let delete = ClientMessage::DeleteMessage {
        message_id: first.id,
    };
    assert_eq!(alice.ask(delete).await.0, Ok(()));
    let week = (Retention::Days7, Retention::Days7);
    set_retention(&mut admin, general, week).await.unwrap();
    clock.advance_seconds(8 * DAY);
    messages_until(&mut admin, general, 0).await;
    for (name, bytes) in [("supprimé", deleted), ("expiré", kept)] {
        let gif = gif_named(&mut alice, name).await;
        let path = format!("/gifs/{}", gif.as_str());
        assert_eq!(get(address, Some(&alice.token), &path).await.body, bytes);
        let sent = gifs_common::send_gif(&mut alice, general, gif, None).await;
        assert!(sent.is_ok(), "{name}");
    }
    server.shutdown().await;
}

/// F252, F84: the state is read from and written to the configuration; an
/// applied change is heard by everyone.
#[tokio::test]
async fn the_library_state_lives_in_the_configuration() {
    let data = tempfile::tempdir().unwrap();
    let (admin_client, chief_client) = (Client::new(), Client::new());
    let admins = format!(
        "admins = [\"{}\", \"{}\"]\n{CHANNELS}",
        admin_client.identity.public_key().to_hex(),
        chief_client.identity.public_key().to_hex()
    );
    let (server, _clock) = start_server(common::config(&admins), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut chief = chief_client.connect(address, "chef", None).await.unwrap();
    let current = chief.get_config().await.unwrap();
    let text = current.toml.as_str();
    assert!(text.contains("gif_library = \"enabled\""), "{text}");
    let disabled = text.replace("gif_library = \"enabled\"", "gif_library = \"disabled\"");
    let disabled = ConfigText::new(disabled).unwrap();
    let plan = chief
        .plan_config(disabled.clone(), current.revision)
        .await
        .unwrap();
    let summaries: Vec<&str> = plan.changes.iter().map(|c| c.summary.as_str()).collect();
    assert_eq!(summaries, ["désactive la banque de GIF"]);
    chief
        .apply_config(disabled, current.revision, DeletionPolicy::Refuse)
        .await
        .unwrap();
    let changed = ServerMessage::GifLibraryChanged {
        state: GifLibraryState::Disabled,
    };
    assert_eq!(alice.wait_for(|m| *m == changed).await, changed);
    let refused = gifs_common::fetch_page(&mut alice, None, None).await;
    assert_eq!(refused.map(|_| ()), Err(ErrorCode::GifLibraryDisabled));
    assert_eq!(
        set_library(&mut admin, GifLibraryState::Enabled).await,
        Ok(())
    );
    let written = chief.get_config().await.unwrap();
    assert!(written.toml.as_str().contains("gif_library = \"enabled\""));
    server.shutdown().await;
}
