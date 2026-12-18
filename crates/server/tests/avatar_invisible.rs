//! Profile pictures of members the others cannot see, against a real
//! server (T108, F301, F302, S12): an Invisible member out of voice changes
//! and loses their picture like an offline one, without any presence; an
//! unknown user has no picture to remove.

mod avatar_common;
mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;

use avatar_common::{GENERAL, changed_for, give, png, remove, told_removed};
use common::{Client, config_with_admin};
use disvoice_protocol::{ErrorCode, ProfileEvent, ServerMessage, Status, UserId};
use files_common::Session;
use profile_common::{fetch_profile, is_presence};
use storage_common::{start_server, until};

/// Everything `observer` receives up to the `avatar_changed` of `user`,
/// which is last; it carries `avatar`.
async fn until_change(
    observer: &mut Session,
    user: UserId,
) -> (Vec<ServerMessage>, Option<disvoice_protocol::AvatarId>) {
    let seen = until(observer, |m| changed_for(m, user).is_some()).await;
    let avatar = seen.last().and_then(|m| changed_for(m, user)).flatten();
    (seen, avatar)
}

/// A presence (`user_connected`, `user_disconnected`, `status_changed`)
/// of `user`?
fn shows(message: &ServerMessage, user: UserId) -> bool {
    let about = match message {
        ServerMessage::UserConnected { user } => user.user_id,
        ServerMessage::UserDisconnected { user_id } => *user_id,
        ServerMessage::Profile(ProfileEvent::StatusChanged { user_id, .. }) => *user_id,
        _ => return false,
    };
    is_presence(message) && about == user
}

/// F302: removing the picture of an unknown user: `forbidden` for a member,
/// `not_found` for an admin.
#[tokio::test]
async fn an_unknown_user_has_no_picture_to_remove() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let unknown = UserId::new(999).unwrap();
    assert_eq!(
        remove(&mut alice, unknown).await.0,
        Err(ErrorCode::Forbidden)
    );
    assert_eq!(
        remove(&mut admin, unknown).await.0,
        Err(ErrorCode::NotFound)
    );
    server.shutdown().await;
}

/// S12, F301, F302: an Invisible member out of voice sets a picture, then an
/// admin removes it: `avatar_changed` goes to everyone (a member and an
/// admin), no presence goes to anyone, and the answers are those for an
/// offline member; only the Invisible member is told of the removal.
#[tokio::test]
async fn an_invisible_member_changes_picture_without_showing() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let mut bob = Session::open_as(address, &Client::new(), "bob", Status::Invisible).await;
    let bob_id = bob.user_id;

    let avatar = give(&mut bob, address, &png(64, 1)).await;
    for observer in [&mut carol, &mut admin] {
        let (seen, given) = until_change(observer, bob_id).await;
        assert_eq!(given, Some(avatar.clone()));
        assert!(!seen.iter().any(|m| shows(m, bob_id)), "{seen:?}");
        assert!(observer.server.users.iter().all(|u| u.user_id != bob_id));
        let profile = fetch_profile(observer, bob_id).await.unwrap();
        assert_eq!(
            (profile.status, profile.avatar),
            (None, Some(avatar.clone()))
        );
    }

    assert_eq!(
        remove(&mut carol, bob_id).await.0,
        Err(ErrorCode::Forbidden)
    );
    let (answer, before) = remove(&mut admin, bob_id).await;
    assert_eq!(answer, Ok(()));
    let (mut seen, given) = until_change(&mut admin, bob_id).await;
    seen.extend(before);
    assert_eq!(given, None);
    assert!(!seen.iter().any(|m| shows(m, bob_id)), "{seen:?}");
    let (seen, given) = until_change(&mut carol, bob_id).await;
    assert_eq!(given, None);
    assert!(
        !seen.iter().any(|m| shows(m, bob_id) || told_removed(m)),
        "{seen:?}"
    );
    bob.wait_for(told_removed).await;
    server.shutdown().await;
}
