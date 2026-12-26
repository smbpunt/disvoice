//! Retention of the direct messages (T126, F367, F368), against a real
//! server with a test clock: `keep` of `[direct_messages]` removes the old
//! messages of every conversation with their files, pinned spared, tells
//! the connected participants and nobody else, keeps everything when it is
//! `"forever"`, and goes on while direct messages are disabled.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod retention_common;
mod storage_common;

use std::time::Duration;

use blocking_common::{GENERAL, apply_edited};
use common::{Client, config_with_admin};
use direct_common::{chat_events, direct_with, received};
use disvoice_protocol::{
    ChangeAction, ChannelId, DeletionPolicy, MessageId, Retention, ServerMessage,
};
use files_common::{Session, stored_files};
use retention_common::{apply_keep, direct_messages_until, direct_storage, with_keep};
use storage_common::{DAY, PASS, history, pin, post, set_retention, start_server, until};

const WEEK: (Retention, Retention) = (Retention::Days7, Retention::Days7);

/// Waits, 5 s at most, for `message` to be deleted from `place`.
async fn deleted(session: &mut Session, place: ChannelId, message: MessageId) {
    let gone = |m: &ServerMessage| {
        matches!(m, ServerMessage::MessageDeleted { channel_id, message_id }
            if *channel_id == place && *message_id == message)
    };
    tokio::time::timeout(Duration::from_secs(5), session.wait_for(gone))
        .await
        .expect("deleted by a retention pass");
}

/// Does `seen` hold the deletion of `message` from `place`?
fn deletes(seen: &[ServerMessage], place: ChannelId, message: MessageId) -> bool {
    seen.iter().any(|m| {
        matches!(m, ServerMessage::MessageDeleted { channel_id, message_id }
            if *channel_id == place && *message_id == message)
    })
}

/// Everything `session` receives until the message `text` of the channel
/// arrives: the witness that it would have received the rest.
async fn until_text(session: &mut Session, text: &str) -> Vec<ServerMessage> {
    until(session, |m| {
        matches!(m, ServerMessage::MessageCreated { message }
            if message.content.as_text().unwrap().body().is_some_and(|b| b.as_str() == text))
    })
    .await
}

/// Ids of the latest page of a history, newest first.
async fn ids(session: &mut Session, place: ChannelId) -> Vec<MessageId> {
    let messages = history(session, place).await;
    messages.iter().map(|message| message.id).collect()
}

/// Does this event name `place`?
fn names(message: &ServerMessage, place: ChannelId) -> bool {
    let text = serde_json::to_string(message).unwrap();
    text.contains(&format!("\"channel_id\":{place}"))
}

/// F368: kept 7 days, a message of 8 days leaves with its file, one of 6
/// days and a pinned one stay; the participant connected learns it; a
/// member of the channel, who learns of the same pass in the channel,
/// hears nothing of the conversation.
#[tokio::test]
async fn a_week_removes_the_old_messages_and_their_files() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let general = root.channel("général");
    set_retention(&mut root, general, WEEK).await.unwrap();
    let public = post(&mut root, address, general, Some("public"), &[]).await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let old = post(&mut alice, address, place, Some("vieux"), &[&[1; 16]]).await;
    let kept = post(&mut alice, address, place, Some("épinglé"), &[&[2; 8]]).await;
    pin(&mut alice, kept.id).await;
    assert_eq!(stored_files(data.path()), 2);
    let actions = apply_edited(&mut root, |toml| with_keep(toml, "7")).await;
    assert_eq!(actions, [ChangeAction::Modify], "nothing is old yet");
    clock.advance_seconds(2 * DAY);
    let young = post(&mut bob, address, place, Some("récent"), &[]).await;
    clock.advance_seconds(6 * DAY);
    deleted(&mut bob, place, old.id).await;
    deleted(&mut carol, general, public.id).await;
    assert_eq!(ids(&mut bob, place).await, [young.id, kept.id]);
    assert_eq!(
        stored_files(data.path()),
        1,
        "the file of the old message left"
    );
    tokio::time::sleep(PASS * 3).await;
    assert_eq!(ids(&mut alice, place).await, [young.id, kept.id]);
    let seen = received(&mut carol).await;
    assert!(
        chat_events(&seen).iter().all(|m| !names(m, place)),
        "{seen:?}"
    );
    server.shutdown().await;
}

/// F368: kept forever (the default), nothing leaves a conversation, while
/// the passes remove the old messages of a channel.
#[tokio::test]
async fn kept_forever_nothing_leaves() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let general = root.channel("général");
    set_retention(&mut root, general, WEEK).await.unwrap();
    let public = post(&mut root, address, general, Some("public"), &[]).await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let private = post(&mut alice, address, place, Some("privé"), &[&[3; 4]]).await;
    clock.advance_seconds(400 * DAY);
    deleted(&mut alice, general, public.id).await;
    tokio::time::sleep(PASS * 3).await;
    assert_eq!(ids(&mut alice, place).await, [private.id]);
    assert_eq!(stored_files(data.path()), 1);
    server.shutdown().await;
}

/// F340, F368: direct messages disabled, the retention still removes
/// their old messages, and tells nobody: alice and bob, connected, learn of
/// the same pass in the channel but nothing of the conversation. Nothing
/// else is erased, and they are gone once enabled again.
#[tokio::test]
async fn the_retention_goes_on_while_direct_messages_are_disabled() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let general = root.channel("général");
    set_retention(&mut root, general, WEEK).await.unwrap();
    let public = post(&mut root, address, general, Some("public"), &[]).await;
    let place = direct_with(&mut alice, bob.user_id).await;
    post(&mut alice, address, place, Some("vieux"), &[]).await;
    clock.advance_seconds(2 * DAY);
    let young = post(&mut alice, address, place, Some("récent"), &[]).await;
    let off = |toml: &str| with_keep(toml, "7").replacen("enabled = true", "enabled = false", 1);
    let actions = apply_edited(&mut root, off).await;
    assert_eq!(actions, [ChangeAction::Modify, ChangeAction::Modify]);
    assert_eq!(direct_storage(&mut root).await.messages, 2);
    clock.advance_seconds(6 * DAY);
    direct_messages_until(&mut root, 1).await;
    tokio::time::sleep(PASS * 3).await;
    post(&mut root, address, general, Some("témoin"), &[]).await;
    for session in [&mut alice, &mut bob] {
        let seen = until_text(session, "témoin").await;
        assert!(deletes(&seen, general, public.id), "the pass reached them");
        let removal = |m: &&ServerMessage| {
            matches!(
                m,
                ServerMessage::MessageDeleted { .. } | ServerMessage::HistoryReset { .. }
            )
        };
        let removals: Vec<_> = seen.iter().filter(removal).collect();
        assert!(removals.iter().all(|m| !names(m, place)), "{removals:?}");
    }
    let on = |toml: &str| toml.replacen("enabled = false", "enabled = true", 1);
    apply_edited(&mut root, on).await;
    assert_eq!(ids(&mut alice, place).await, [young.id]);
    server.shutdown().await;
}

/// F367, F89: `keep` shortened so that messages leave right away is a
/// deletion, refused without `allow`; lengthened, or shortened while
/// nothing is that old, it is not.
#[tokio::test]
async fn a_shortened_keep_is_a_deletion() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let old = post(&mut alice, address, place, Some("vieux"), &[]).await;
    clock.advance_seconds(10 * DAY);
    let refuse = DeletionPolicy::Refuse;
    assert_eq!(
        apply_keep(&mut root, "30", refuse).await,
        Ok(vec![ChangeAction::Modify])
    );
    assert_eq!(
        retention_common::plan_keep(&mut root, "7").await,
        [ChangeAction::Delete]
    );
    assert_eq!(
        apply_keep(&mut root, "7", refuse).await,
        Err(disvoice_protocol::ErrorCode::DeletionsNotAllowed)
    );
    assert_eq!(
        retention_common::plan_keep(&mut root, "90").await,
        [ChangeAction::Modify]
    );
    tokio::time::sleep(PASS * 3).await;
    assert_eq!(ids(&mut alice, place).await, [old.id], "nothing applied");
    let allowed = apply_keep(&mut root, "7", DeletionPolicy::Allow).await;
    assert_eq!(allowed, Ok(vec![ChangeAction::Delete]));
    direct_messages_until(&mut root, 0).await;
    server.shutdown().await;
}
