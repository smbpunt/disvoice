//! Parts of the profile switched off by the server (T106, F312), against a
//! real server: `[profile]` in the file and applied live, each part refused
//! while off, read empty by a member and whole by an admin, data back once
//! on again.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use common::{Client, config_with_admin};
use disvoice_protocol::{
    ChangeAction, ClientMessage, ConfigEvent, ConfigRequest, ConfigText, DeletionPolicy, ErrorCode,
    FeatureState, LinkSite, ProfileEvent, ProfileFeatures, ServerMessage,
};
use files_common::Session;
use profile_common::{
    GENERAL, clear_tagline, fetch_profile, link, remove_link, set_links, set_tagline, tagline,
};
use storage_common::start_server;

/// The answer of `request`, received before or after its `ack`.
async fn answer<T>(
    session: &mut Session,
    request: ClientMessage,
    wanted: impl Fn(&ServerMessage) -> Option<T>,
) -> T {
    let (answer, before) = session.ask(request).await;
    assert_eq!(answer, Ok(()));
    if let Some(found) = before.iter().find_map(&wanted) {
        return found;
    }
    let message = session.wait_for(|m| wanted(m).is_some()).await;
    wanted(&message).expect("answer")
}

/// The configuration text and its revision, as `admin`.
async fn current(admin: &mut Session) -> (ConfigText, disvoice_protocol::ConfigRevision) {
    answer(
        admin,
        ClientMessage::Config(ConfigRequest::GetConfig),
        |m| match m {
            ServerMessage::Config(ConfigEvent::Config { toml, revision }) => {
                Some((toml.clone(), *revision))
            }
            _ => None,
        },
    )
    .await
}

/// Applies the current configuration, edited by `edit`, as `admin`; the
/// changes applied.
async fn apply_edited(admin: &mut Session, edit: impl Fn(&str) -> String) -> Vec<ChangeAction> {
    let (toml, revision) = current(admin).await;
    let edited = edit(toml.as_str());
    assert_ne!(edited, toml.as_str(), "the edit changes nothing");
    let apply = ClientMessage::Config(ConfigRequest::ApplyConfig {
        toml: ConfigText::new(edited).unwrap(),
        base_revision: revision,
        deletions: DeletionPolicy::Refuse,
    });
    let changes = answer(admin, apply, |m| match m {
        ServerMessage::Config(ConfigEvent::ConfigApplied { changes, .. }) => Some(changes.clone()),
        _ => None,
    })
    .await;
    changes.into_iter().map(|change| change.action).collect()
}

fn features_changed(features: ProfileFeatures) -> ServerMessage {
    ServerMessage::Profile(ProfileEvent::ProfileFeaturesChanged { features })
}

fn off(links: FeatureState, taglines: FeatureState) -> ProfileFeatures {
    ProfileFeatures {
        photos: FeatureState::Enabled,
        links,
        taglines,
    }
}

/// Links and taglines switched off live: everyone hears it, a member is
/// refused and reads them empty, an admin reads them whole and may still
/// remove; on again, the data are back. The file says `false`, and the plan
/// deletes nothing.
#[tokio::test]
async fn disabled_parts_are_refused_and_come_back() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, GENERAL);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    assert_eq!(bob.server.profile_features, ProfileFeatures::default());
    let bob_id = bob.user_id;
    let (steam, github) = (link(LinkSite::Steam, "bob"), link(LinkSite::Github, "bob"));
    assert_eq!(set_tagline(&mut bob, Some("Salut")).await.0, Ok(()));
    let both = [steam.clone(), github.clone()];
    assert_eq!(set_links(&mut bob, &both).await.0, Ok(()));
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let carol_id = carol.user_id;
    assert_eq!(set_tagline(&mut carol, Some("Carol")).await.0, Ok(()));

    let disable = |text: &str| {
        text.replace("links = true", "links = false")
            .replace("taglines = true", "taglines = false")
    };
    let actions = apply_edited(&mut admin, disable).await;
    assert_eq!(actions, [ChangeAction::Modify]);
    let disabled = off(FeatureState::Disabled, FeatureState::Disabled);
    bob.wait_for(|m| *m == features_changed(disabled)).await;
    let mut late = Session::open(address, &Client::new(), "dave").await;
    assert_eq!(late.server.profile_features, disabled);

    let refused = Err(ErrorCode::ProfilePartDisabled);
    assert_eq!(set_tagline(&mut bob, Some("Autre")).await.0, refused);
    assert_eq!(set_tagline(&mut bob, None).await.0, refused);
    assert_eq!(set_links(&mut bob, &[]).await.0, refused);
    for reader in [&mut bob, &mut late] {
        let read = fetch_profile(reader, bob_id).await.unwrap();
        assert_eq!((read.tagline, read.links.as_slice().len()), (None, 0));
    }
    let read = fetch_profile(&mut admin, bob_id).await.unwrap();
    assert_eq!(read.tagline, Some(tagline("Salut")));
    assert_eq!(read.links.as_slice(), both);
    assert_eq!(remove_link(&mut admin, bob_id, github).await.0, Ok(()));
    assert_eq!(clear_tagline(&mut admin, carol_id).await.0, Ok(()));

    let enable = |text: &str| text.replace("links = false", "links = true");
    assert_eq!(
        apply_edited(&mut admin, enable).await,
        [ChangeAction::Modify]
    );
    let links_back = off(FeatureState::Enabled, FeatureState::Disabled);
    bob.wait_for(|m| *m == features_changed(links_back)).await;
    let read = fetch_profile(&mut bob, bob_id).await.unwrap();
    assert_eq!(
        (read.tagline, read.links.as_slice()),
        (None, [steam].as_slice())
    );
    assert_eq!(set_tagline(&mut bob, Some("Autre")).await.0, refused);

    let enable = |text: &str| text.replace("taglines = false", "taglines = true");
    assert_eq!(
        apply_edited(&mut admin, enable).await,
        [ChangeAction::Modify]
    );
    bob.wait_for(|m| *m == features_changed(ProfileFeatures::default()))
        .await;
    let read = fetch_profile(&mut late, bob_id).await.unwrap();
    assert_eq!(read.tagline, Some(tagline("Salut")));
    let read = fetch_profile(&mut late, carol_id).await.unwrap();
    assert_eq!(read.tagline, None, "removed while off");
    server.shutdown().await;
}

/// `[profile]` given in the file at startup: written back by the server
/// with each part, read by the sessions, refused to an admin's own change
/// too.
#[tokio::test]
async fn the_profile_section_is_read_and_written_back() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let extra = format!("{GENERAL}\n[profile]\ntaglines = false\n");
    let config = config_with_admin(&admin_client, &extra);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let expected = off(FeatureState::Enabled, FeatureState::Disabled);
    assert_eq!(admin.server.profile_features, expected);
    let text = current(&mut admin).await.0.as_str().to_owned();
    for line in [
        "[profile]",
        "photos = true",
        "links = true",
        "taglines = false",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    let refused = Err(ErrorCode::ProfilePartDisabled);
    assert_eq!(set_tagline(&mut admin, Some("Admin")).await.0, refused);
    server.shutdown().await;
}
