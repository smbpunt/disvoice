//! No admin tool shows a direct message, against a real server (F329,
//! F330): neither the layout, nor the configuration and its mirror file,
//! nor the search on the whole server, nor the heaviest channels and the
//! largest files of the storage view; an applied configuration and the
//! retention of the channels leave the conversations alone.

mod common;
mod direct_common;
mod files_common;
mod mirror_common;
mod raw_common;
mod storage_common;
mod support;

use common::{Client, config_with_admin};
use direct_common::{direct_with, list, places};
use disvoice_protocol::{
    ChannelId, ClientMessage, ConfigEvent, ConfigRequest, ConfigRevision, ConfigText,
    DeletionPolicy, ErrorCode, ProfileEvent, ProfileRequest, Retention, SearchQuery, SearchScope,
    ServerMessage,
};
use files_common::Session;
use mirror_common::{Paths, channel_block, mirror_file, start_mirrored};
use storage_common::{DAY, PASS, fetch, history, messages_until, set_retention, start_server};

const CHANNELS: &str = "\
[[channels]]\nname = \"général\"\ntype = \"text\"\n\
[[channels]]\nname = \"salon\"\ntype = \"voice\"\n";

/// Search on `scope`: the number of results.
async fn found(session: &mut Session, scope: SearchScope, text: &str) -> usize {
    let request = ClientMessage::SearchMessages {
        scope,
        query: SearchQuery::new(text).unwrap(),
        before: None,
    };
    session.ask(request).await.0.unwrap();
    let page = session
        .wait_for(|m| matches!(m, ServerMessage::SearchResults { .. }))
        .await;
    let ServerMessage::SearchResults { messages, .. } = page else {
        unreachable!()
    };
    messages.len()
}

/// The configuration as `get_config` gives it.
async fn get_config(admin: &mut Session) -> (ConfigText, ConfigRevision) {
    let request = ClientMessage::Config(ConfigRequest::GetConfig);
    admin.ask(request).await.0.unwrap();
    let answer = admin
        .wait_for(|m| matches!(m, ServerMessage::Config(ConfigEvent::Config { .. })))
        .await;
    let ServerMessage::Config(ConfigEvent::Config { toml, revision }) = answer else {
        unreachable!()
    };
    (toml, revision)
}

/// Channel blocks of a configuration, comments left out.
fn channel_blocks(text: &str) -> usize {
    text.lines().filter(|line| *line == "[[channels]]").count()
}

/// The configuration without the block of channel `name`.
fn without_channel(text: &str, name: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let named = format!("name = \"{name}\"");
    let at = lines.iter().position(|line| *line == named).unwrap();
    let start = lines[..at]
        .iter()
        .rposition(|line| *line == "[[channels]]")
        .unwrap();
    let end = lines[at..]
        .iter()
        .position(|line| line.starts_with("[["))
        .map_or(lines.len(), |offset| at + offset);
    let mut kept = lines[..start].to_vec();
    kept.extend(&lines[end..]);
    kept.join("\n")
}

/// A direct message between two new members, with a message and a file
/// named `secret.bin`; returns the participant who wrote and the place.
async fn secret_conversation(server: std::net::SocketAddr) -> (Session, Session, ChannelId) {
    let mut alice = Session::open(server, &Client::new(), "alice").await;
    let bob = Session::open(server, &Client::new(), "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let upload = alice.upload(server, place, "secret.bin", &[3; 50]).await;
    alice.send(place, Some("secret"), &[upload]).await.unwrap();
    (alice, bob, place)
}

/// F330: layout, configuration, search on the server and storage view
/// show nothing of a conversation; its files count in the total only.
#[tokio::test]
async fn no_admin_tool_shows_a_conversation() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let (mut alice, _bob, place) = secret_conversation(address).await;
    let mut root = Session::open(address, &admin, "root").await;
    let ids: Vec<ChannelId> = root.server.channels.iter().map(|c| c.id).collect();
    assert_eq!(ids.len(), 2);
    assert!(!ids.contains(&place));
    let (toml, _) = get_config(&mut root).await;
    assert_eq!(channel_blocks(toml.as_str()), 2, "{}", toml.as_str());
    assert!(!toml.as_str().contains("secret"));
    assert_eq!(
        found(
            &mut alice,
            SearchScope::Channel { channel_id: place },
            "secret"
        )
        .await,
        1
    );
    assert_eq!(found(&mut alice, SearchScope::Server, "secret").await, 0);
    assert_eq!(found(&mut root, SearchScope::Server, "secret").await, 0);
    let report = fetch(&mut root).await.unwrap();
    assert!(report.channels.iter().all(|c| c.channel_id != place));
    assert!(report.largest.iter().all(|f| f.channel_id != place));
    assert!(report.largest.is_empty(), "{:?}", report.largest);
    assert_eq!(report.files_bytes, 50, "counted in the total");
    let ask = ClientMessage::Profile(ProfileRequest::FetchProfile {
        user_id: alice.user_id,
    });
    root.ask(ask).await.0.unwrap();
    let card = root
        .wait_for(|m| matches!(m, ServerMessage::Profile(ProfileEvent::Profile { .. })))
        .await;
    let ServerMessage::Profile(ProfileEvent::Profile { profile, .. }) = card else {
        unreachable!()
    };
    assert_eq!(
        profile.message_count.get(),
        0,
        "private messages not counted"
    );
    server.shutdown().await;
}

/// F329, F330: an applied configuration that deletes channels, and the
/// retention of every channel, leave the conversation and its history.
#[tokio::test]
async fn configuration_and_retention_spare_conversations() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, clock) = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let (mut alice, _bob, place) = secret_conversation(address).await;
    let mut root = Session::open(address, &admin, "root").await;
    let general = root.channel("général");
    root.send(general, Some("vieux"), &[]).await.unwrap();
    let week = (Retention::Days7, Retention::Days7);
    set_retention(&mut root, general, week).await.unwrap();
    assert_eq!(
        set_retention(&mut root, place, week).await,
        Err(ErrorCode::NotFound)
    );
    let (toml, revision) = get_config(&mut root).await;
    let request = ClientMessage::Config(ConfigRequest::ApplyConfig {
        toml: ConfigText::new(without_channel(toml.as_str(), "salon")).unwrap(),
        base_revision: revision,
        deletions: DeletionPolicy::Allow,
    });
    root.ask(request).await.0.unwrap();
    root.wait_for(|m| matches!(m, ServerMessage::Config(ConfigEvent::ConfigApplied { .. })))
        .await;
    let (applied, _) = get_config(&mut root).await;
    assert!(!applied.as_str().contains("salon"), "{}", applied.as_str());
    clock.advance_seconds(30 * DAY);
    messages_until(&mut root, general, 0).await;
    tokio::time::sleep(PASS * 4).await;
    let messages = history(&mut alice, place).await;
    assert_eq!(messages.len(), 1);
    assert_eq!(places(&list(&mut alice).await.conversations), [place]);
    assert_eq!(fetch(&mut root).await.unwrap().files_bytes, 50);
    server.shutdown().await;
}

/// F330: the mirror file, rewritten after a change of the layout, holds the
/// channels only.
#[tokio::test]
async fn the_mirror_file_shows_no_conversation() {
    let paths = Paths::new();
    let admin = Client::new();
    paths.write(&mirror_file(
        &admin,
        &channel_block(None, "général", "text"),
    ));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let (_alice, _bob, _place) = secret_conversation(address).await;
    let mut root = Session::open(address, &admin, "root").await;
    let create = ClientMessage::CreateChannel {
        category_id: None,
        name: disvoice_protocol::ChannelName::new("nouveau").unwrap(),
        channel_type: disvoice_protocol::ChannelType::Text,
    };
    assert_eq!(root.ask(create).await.0, Ok(()));
    let text = paths.file_until(|text| text.contains("nouveau")).await;
    assert_eq!(channel_blocks(&text), 2, "{text}");
    assert!(!text.contains("secret"));
    server.shutdown().await;
}
