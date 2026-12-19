//! A member banned and unbanned through the configuration file (T124,
//! F332, F378), against a real server: their conversations follow as for
//! `ban`, their profile says `banned`, they cannot come back and their file
//! token no longer opens anything.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;

use blocking_common::{GENERAL, apply_edited, apply_edited_with};
use common::{Client, config_with_admin};
use direct_common::{direct_with, group_with, listed, received, updates};
use disvoice_client_core::ConnectError;
use disvoice_protocol::{
    ChangeAction, ChannelId, ConversationChange, ConversationState, ConversationUpdateParts,
    DeletionPolicy, DirectAvailability, ErrorCode, PublicKey, UserId,
};
use files_common::{Session, get};
use profile_common::fetch_profile;
use storage_common::start_server;

/// The file with a `[[bans]]` block for `key`.
fn with_ban(toml: &str, key: PublicKey) -> String {
    format!("{toml}\n[[bans]]\npublic_key = \"{}\"\n", key.to_hex())
}

/// The file without the `[[bans]]` block of `key`, nor its comments.
fn without_ban(toml: &str, key: PublicKey) -> String {
    let lines: Vec<&str> = toml.lines().collect();
    let wanted = format!("\"{}\"", key.to_hex());
    let end = lines.iter().position(|l| l.contains(&wanted)).expect("ban");
    let start = lines[..end]
        .iter()
        .rposition(|l| l.trim() == "[[bans]]")
        .expect("block");
    let mut kept = lines[..start].to_vec();
    kept.extend(&lines[end + 1..]);
    kept.join("\n") + "\n"
}

/// The direct availability of `user` in the profile `session` reads.
async fn availability(session: &mut Session, user: UserId) -> DirectAvailability {
    fetch_profile(session, user).await.unwrap().direct
}

/// The changes a ban brings to the other participant: the direct message
/// `place` read only, `successor` manager of `group`.
fn banned_seen(
    changed: &[ConversationUpdateParts],
    (place, group): (ChannelId, ChannelId),
    successor: UserId,
) {
    let mut changed = changed.to_vec();
    changed.sort_by_key(|update| update.channel_id);
    assert_eq!(changed.len(), 2, "{changed:?}");
    assert_eq!(changed[0].channel_id, place);
    assert_eq!(changed[0].change, ConversationChange::StateChanged);
    assert_eq!(changed[0].state, ConversationState::ReadOnly);
    assert_eq!(changed[1].channel_id, group);
    assert_eq!(changed[1].change, ConversationChange::ManagerChanged);
    assert_eq!(changed[1].manager, Some(successor));
}

/// F332, F378: banned by the file, the other member of a direct message
/// sees it read only and the group of the banned manager passes to the
/// next participant; the profile says `banned`; reconnecting is refused
/// and the file token of the banned member opens nothing. Unbanned by the
/// file, the direct message opens again and the group keeps its manager.
#[tokio::test]
async fn a_ban_through_the_file_follows_the_conversations() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob_client = Client::new();
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let upload = bob.upload(address, place, "à moi.bin", &[3; 8]).await;
    let sent = bob.send(place, Some("fichier"), &[upload]).await.unwrap();
    let file = format!("/files/{}", sent.content.attachments()[0].id);
    assert_eq!(get(address, Some(&bob.token), &file).await.status, 200);
    let group = group_with(&mut bob, &[alice.user_id, carol.user_id]).await;
    received(&mut alice).await;
    let key = bob_client.identity.public_key();
    let actions = apply_edited(&mut root, |toml| with_ban(toml, key)).await;
    assert_eq!(actions, [ChangeAction::Create]);
    let successor = alice.user_id.min(carol.user_id);
    let changed = updates(&received(&mut alice).await);
    banned_seen(&changed, (place, group), successor);
    assert_eq!(
        availability(&mut alice, bob.user_id).await,
        DirectAvailability::Banned
    );
    let again = bob_client.connect(address, "bob", None).await.map(|_| ());
    assert!(matches!(
        again,
        Err(ConnectError::Rejected(ErrorCode::Banned { .. }))
    ));
    assert_eq!(get(address, Some(&bob.token), &file).await.status, 401);
    let allow = DeletionPolicy::Allow;
    let actions = apply_edited_with(&mut root, allow, |toml| without_ban(toml, key)).await;
    assert_eq!(actions, [ChangeAction::Delete]);
    let changed = updates(&received(&mut alice).await);
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert_eq!(changed[0].channel_id, place);
    assert_eq!(changed[0].state, ConversationState::Open);
    let manager = listed(&mut alice, group).await.unwrap().parts().manager;
    assert_eq!(manager, Some(successor));
    assert_eq!(
        availability(&mut alice, bob.user_id).await,
        DirectAvailability::Available
    );
    drop(carol);
    server.shutdown().await;
}
