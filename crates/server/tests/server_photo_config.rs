//! `server_photo` of the configuration file against a real server (T128,
//! F366, F367): disabled, the picture is neither given, served nor
//! changeable, everyone hears it gone; enabled again, it comes back; the
//! state of the profile pictures and that of the server picture leave each
//! other alone.

mod avatar_common;
mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod server_photo_common;

use avatar_common::{GENERAL, download, png, switch_pictures_off};
use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{ChangeAction, ErrorCode, FeatureState, ServerFeatures};
use files_common::{Session, stored_files};
use server_photo_common::{begin, changed, features, give, next_change, remove, send, set, switch};

/// Waits for the next `server_features_changed` of `session`.
async fn next_features(session: &mut Session) -> ServerFeatures {
    let message = session.wait_for(|m| features(m).is_some()).await;
    features(&message).expect("server_features_changed")
}

/// F366, F367: disabling is a `modify`; everyone hears the feature off and
/// the picture gone, a newcomer gets `null`, the route answers `404`, and
/// every change is refused (`server_photo_disabled`), the member still
/// `forbidden` first. Nothing is erased: enabled again, the same picture
/// comes back to everyone.
#[tokio::test]
async fn a_disabled_picture_is_hidden_kept_and_comes_back() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let photo = give(&mut root, address, &png(400, 1)).await;
    assert_eq!(next_change(&mut bob, &[]).await, Some(photo.clone()));
    let pending = send(&mut root, address, &png(400, 2)).await;

    let actions = switch(&mut root, false).await;
    assert_eq!(actions, [ChangeAction::Modify]);
    let off = ServerFeatures {
        server_photo: FeatureState::Disabled,
        // Not served yet (T205).
        playback: FeatureState::Disabled,
        ..ServerFeatures::default()
    };
    for session in [&mut bob, &mut root] {
        assert_eq!(next_features(session).await, off);
        assert_eq!(next_change(session, &[]).await, None);
    }
    let carol = Session::open(address, &Client::new(), "carol").await;
    assert_eq!(carol.server.photo, None);
    assert_eq!(carol.server.features, off);
    let hidden = download(address, Some(&carol.token), &photo).await;
    assert_eq!(hidden.status, 404);
    let disabled = ErrorCode::ServerPhotoDisabled;
    assert_eq!(begin(&mut root, 100).await, Err(disabled.clone()));
    assert_eq!(set(&mut root, pending).await.0, Err(disabled.clone()));
    assert_eq!(remove(&mut root).await.0, Err(disabled));
    assert_eq!(begin(&mut bob, 100).await, Err(ErrorCode::Forbidden));
    assert_eq!(stored_files(data.path()), 2, "nothing is erased");

    switch(&mut root, true).await;
    let on = ServerFeatures {
        server_photo: FeatureState::Enabled,
        ..off
    };
    assert_eq!(next_features(&mut bob).await, on);
    assert_eq!(next_change(&mut bob, &[]).await, Some(photo.clone()));
    let dave = Session::open(address, &Client::new(), "dave").await;
    assert_eq!(dave.server.photo, Some(photo.clone()));
    let served = download(address, Some(&dave.token), &photo).await;
    assert_eq!(served.status, 200);
    server.shutdown().await;
}

/// F366: disabled while no picture is set, the change still tells everyone
/// `null`; enabled again, still `null`.
#[tokio::test]
async fn switching_without_picture_tells_null() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    for enabled in [false, true] {
        switch(&mut root, enabled).await;
        let message = bob.wait_for(|m| changed(m).is_some()).await;
        assert_eq!(changed(&message), Some(None));
    }
    server.shutdown().await;
}

/// F312, F366: the profile pictures disabled leave the picture of the
/// server served and changeable; the picture of the server disabled leaves
/// the profile pictures served.
#[tokio::test]
async fn profile_pictures_and_server_picture_are_independent() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let avatar = avatar_common::give(&mut alice, address, &png(100, 1)).await;
    let photo = give(&mut root, address, &png(100, 2)).await;

    switch_pictures_off(&mut root).await;
    assert_eq!(
        download(address, Some(&alice.token), &avatar).await.status,
        404
    );
    let served = download(address, Some(&alice.token), &photo).await;
    assert_eq!(served.status, 200);
    let replaced = give(&mut root, address, &png(100, 3)).await;
    assert_ne!(replaced, photo);

    let edit = |toml: &str| toml.replacen("photos = false", "photos = true", 1);
    blocking_common::apply_edited(&mut root, edit).await;
    switch(&mut root, false).await;
    assert_eq!(
        download(address, Some(&alice.token), &replaced)
            .await
            .status,
        404
    );
    let served = download(address, Some(&alice.token), &avatar).await;
    assert_eq!(served.status, 200);
    server.shutdown().await;
}
