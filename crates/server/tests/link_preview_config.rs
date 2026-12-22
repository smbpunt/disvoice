//! `[link_previews]` of the configuration against a real server (F398,
//! F399, F400): applied from the first start, applied hot from the file and
//! from `apply_config` (the path of the MCP server too), and the file kept
//! up to date after a change from a client; each change heard by the
//! admins, the state by everyone.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod mirror_common;
mod preview_common;
mod raw_common;
mod support;

use common::Client;
use disvoice_protocol::{
    ChangeAction, ClientMessage, DirectEvent, FeatureState, LinkPreviewEvent, LinkPreviewRequest,
    LinkPreviewSettings, ServerMessage,
};
use files_common::Session;
use mirror_common::{Paths, mirror_file, start_mirrored};
use preview_common::{set_settings, settings};

fn settings_of(message: &ServerMessage) -> Option<LinkPreviewSettings> {
    match message {
        ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewSettings(settings)) => {
            Some(settings.clone())
        }
        _ => None,
    }
}

fn features_of(message: &ServerMessage) -> Option<FeatureState> {
    match message {
        ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { features }) => {
            Some(features.link_previews)
        }
        _ => None,
    }
}

async fn get_settings(session: &mut Session) -> LinkPreviewSettings {
    let request = ClientMessage::LinkPreview(LinkPreviewRequest::GetLinkPreviewSettings);
    session.ask(request).await.0.unwrap();
    let found = session.wait_for(|m| settings_of(m).is_some()).await;
    settings_of(&found).unwrap_or_else(|| unreachable!())
}

const PREVIEWS: &str = "# Mes aperçus.\n[link_previews]\nenabled = false\n\
     allowed_domains = []\nblocked_domains = [\"Evil.Example.\"]\n";

/// F398, F399: the section of the file is applied from the first start,
/// its domains in their form.
#[tokio::test]
async fn the_file_sets_the_previews_from_the_first_start() {
    let admin = Client::new();
    let paths = Paths::new();
    paths.write(&mirror_file(&admin, PREVIEWS));
    let server = start_mirrored(&paths).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    assert_eq!(root.server.features.link_previews, FeatureState::Disabled);
    let expected = settings(FeatureState::Disabled, &[], &["evil.example"]);
    assert_eq!(get_settings(&mut root).await, expected);
    server.shutdown().await;
}

/// F398, F399: a file edited is applied hot: the admins hear the settings,
/// everyone the state; a client change writes the file, its comment kept.
#[tokio::test]
async fn the_file_and_the_clients_keep_each_other_up_to_date() {
    let admin = Client::new();
    let paths = Paths::new();
    paths.write(&mirror_file(&admin, PREVIEWS));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let text = paths
        .read()
        .replace("enabled = false", "enabled = true")
        .replace("allowed_domains = []", "allowed_domains = [\"a.example\"]");
    paths.write(&text);
    let heard = root.wait_for(|m| settings_of(m).is_some()).await;
    let expected = settings(FeatureState::Enabled, &["a.example"], &["evil.example"]);
    assert_eq!(settings_of(&heard), Some(expected));
    let state = bob.wait_for(|m| features_of(m).is_some()).await;
    assert_eq!(features_of(&state), Some(FeatureState::Enabled));
    let wanted = settings(FeatureState::Enabled, &[], &["b.example", "c.example"]);
    set_settings(&mut root, wanted).await.unwrap();
    let file = paths
        .file_until(|text| text.contains("blocked_domains = [\"b.example\", \"c.example\"]"))
        .await;
    assert!(file.contains("allowed_domains = []"), "{file}");
    assert!(file.contains("# Mes aperçus."), "{file}");
    assert!(file.contains("# Notes de l'admin, à garder."), "{file}");
    server.shutdown().await;
}

/// F399: `apply_config`, the path of the MCP server too, changes the
/// previews like the file: a `modify`, heard by everyone.
#[tokio::test]
async fn apply_config_changes_the_previews() {
    let admin = Client::new();
    let paths = Paths::new();
    paths.write(&mirror_file(&admin, ""));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let actions = blocking_common::apply_edited(&mut root, |toml| {
        let at = toml
            .find("[link_previews]")
            .expect("the section is rendered");
        let (head, tail) = toml.split_at(at);
        format!(
            "{head}{}",
            tail.replacen("enabled = true", "enabled = false", 1)
        )
    })
    .await;
    assert_eq!(actions, [ChangeAction::Modify]);
    let state = bob.wait_for(|m| features_of(m).is_some()).await;
    assert_eq!(features_of(&state), Some(FeatureState::Disabled));
    let expected = settings(FeatureState::Disabled, &[], &[]);
    assert_eq!(get_settings(&mut root).await, expected);
    paths
        .file_until(|text| {
            let at = text.find("[link_previews]");
            at.is_some_and(|at| text[at..].contains("enabled = false"))
        })
        .await;
    server.shutdown().await;
}
