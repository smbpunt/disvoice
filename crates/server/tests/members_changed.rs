//! `members_changed` (F584), against a real server: after a departure once
//! its date can be read, after a ban, its lifting and a role, from wherever
//! they come, for the admins alone.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod last_seen_common;
mod members_common;
mod mirror_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use blocking_common::apply_edited_with;
use common::{Client, config, config_with_admin};
use disvoice_client_core::Role;
use disvoice_protocol::{
    ClientMessage, DeletionPolicy, DisconnectReason, PublicKey, ServerMessage, Status,
};
use files_common::Session;
use last_seen_common::{World, at, date_in, fetch_status};
use members_common::{ban, bans_page, changes, heard, is_members_changed, last_seen, unban};
use mirror_common::{Paths, mirror_file, start_mirrored};
use profile_common::{WITH_VOICE, disconnected, is_voice_joined, join_voice, set_status};
use storage_common::start_server;

fn role(session: &Session, role: Role) -> ClientMessage {
    let user_id = session.user_id;
    common::roles::set_role(user_id, role)
}

/// However someone leaves, the admin is told once, after
/// `user_disconnected`, and reads the date at once; a member is told
/// nothing.
#[tokio::test]
async fn a_departure_is_told_once_its_date_is_written() {
    let mut world = World::open().await;
    let mut carol = world.enter(&Client::new(), "carol", Status::Online).await;
    for (n, way) in ["closed", "kicked", "invisible", "replaced"]
        .into_iter()
        .enumerate()
    {
        let client = Client::new();
        let mut bob = world
            .enter(&client, &format!("bob{n}"), Status::Online)
            .await;
        let user_id = bob.user_id;
        world.clock.advance_seconds(10);
        let mut kept = None;
        match way {
            "closed" => drop(bob),
            "kicked" => {
                let kick = ClientMessage::Kick { user_id };
                world.admin.ask(kick).await.0.unwrap();
            }
            "invisible" => {
                set_status(&mut bob, Status::Invisible).await.0.unwrap();
                kept = Some(bob);
            }
            _ => kept = Some(world.enter(&client, "bob3", Status::Invisible).await),
        }
        let gone = disconnected(user_id);
        world.admin.wait_for(|m| *m == gone).await;
        world.admin.wait_for(is_members_changed).await;
        let expected = at(10 * (i64::try_from(n).unwrap() + 1));
        assert_eq!(date_in(world.data.path(), user_id), expected, "{way}");
        let read = last_seen(&mut world.admin, user_id).await;
        assert_eq!(read, Some(expected), "{way}");
        assert_eq!(changes(&heard(&mut world.admin).await), 0, "{way}: once");
        drop(kept);
    }
    assert_eq!(changes(&heard(&mut carol).await), 0, "a member");
    world.stop().await;
}

/// X177: turning invisible in voice writes the date, but the announcement
/// waits for the voice exit, when the others stop seeing them.
#[tokio::test]
async fn an_invisible_member_in_voice_is_told_at_the_voice_exit() {
    let mut world = World::open().await;
    let mut bob = world.enter(&Client::new(), "bob", Status::Online).await;
    let bob_id = bob.user_id;
    bob.ask(join_voice(&bob, "salon")).await.0.unwrap();
    world.admin.wait_for(|m| is_voice_joined(m, bob_id)).await;
    world.clock.advance_seconds(10);
    set_status(&mut bob, Status::Invisible).await.0.unwrap();
    world.dated(bob_id, at(10)).await;
    assert_eq!(changes(&heard(&mut world.admin).await), 0);
    assert_eq!(last_seen(&mut world.admin, bob_id).await, None);

    world.clock.advance_seconds(10);
    bob.ask(ClientMessage::LeaveVoice).await.0.unwrap();
    world.admin.wait_for(|m| *m == disconnected(bob_id)).await;
    world.admin.wait_for(is_members_changed).await;
    assert_eq!(last_seen(&mut world.admin, bob_id).await, Some(at(10)));
    assert_eq!(fetch_status(&mut bob).await, Some(Status::Invisible));
    world.stop().await;
}

/// By a client, on someone connected or not, on a ban of someone who never
/// came too: once each; a refusal is not told.
#[tokio::test]
async fn an_admin_who_acts_is_told_with_the_others() {
    let mut world = World::open().await;
    let bob_client = Client::new();
    let bob = world.enter(&bob_client, "bob", Status::Online).await;
    let mut second = world.enter(&Client::new(), "second", Status::Online).await;
    let mut carol = world.enter(&Client::new(), "carol", Status::Online).await;
    let promoted = world.admin.ask(role(&second, Role::Admin)).await.0;
    assert_eq!(promoted, Ok(()));
    second.wait_for(is_members_changed).await;
    heard(&mut world.admin).await;

    let key = bob_client.identity.public_key();
    let (promote, demote) = (role(&bob, Role::Admin), role(&bob, Role::Member));
    let banned = ban(bob.user_id);
    let requests = [
        (promote.clone(), true, 1),
        (demote.clone(), true, 1),
        // Connected: gone, then banned.
        (banned.clone(), true, 2),
        // Banned again: the terms of the ban change.
        (banned.clone(), true, 1),
        (unban(key), true, 1),
        (unban(key), false, 0),
        // Offline from now on.
        (promote, true, 1),
        (demote, true, 1),
        (banned, true, 1),
        (unban(key), true, 1),
    ];
    for (n, (request, accepted, expected)) in requests.into_iter().enumerate() {
        let (answer, mut told) = world.admin.ask(request).await;
        assert_eq!(answer.is_ok(), accepted, "{n}: {answer:?}");
        told.extend(heard(&mut world.admin).await);
        assert_eq!(changes(&told), expected, "{n}: {told:?}");
        assert_eq!(changes(&heard(&mut second).await), expected, "{n}");
    }
    assert_eq!(changes(&heard(&mut carol).await), 0, "a member");
    world.stop().await;
}

fn ban_block(key: &PublicKey) -> String {
    format!("\n[[bans]]\npublic_key = \"{}\"\n", key.to_hex())
}

/// The file without its only ban, whose comments may stay.
fn without_ban(toml: &str) -> String {
    let lines: Vec<&str> = toml.lines().collect();
    let start = lines.iter().position(|line| line.trim() == "[[bans]]");
    let (before, block) = lines.split_at(start.expect("a ban"));
    let key = block.iter().position(|l| l.starts_with("public_key"));
    let after = &block[key.expect("its key") + 1..];
    [before, after].concat().join("\n") + "\n"
}

/// Applies the configuration edited by `edit`: told once, and `banned` bans
/// are left.
async fn applied(world: &mut World, banned: u64, edit: impl Fn(&str) -> String) {
    apply_edited_with(&mut world.admin, DeletionPolicy::Allow, edit).await;
    let told = heard(&mut world.admin).await;
    assert_eq!(changes(&told), 1, "{told:?}");
    let page = bans_page(&mut world.admin, None, None).await.unwrap();
    assert_eq!(page.total, banned);
}

/// By the configuration an admin or the MCP applies: a ban set and lifted,
/// of someone who never came, and an admin added and removed.
#[tokio::test]
async fn an_applied_configuration_is_told() {
    let mut world = World::open().await;
    let bob_client = Client::new();
    let bob = world.enter(&bob_client, "bob", Status::Online).await;
    world.close(bob).await;
    heard(&mut world.admin).await;
    let key = bob_client.identity.public_key().to_hex();
    let block = ban_block(&Client::new().identity.public_key());
    let first = format!("\"{}\"", world.admin_client.identity.public_key().to_hex());
    let both = format!("{first}, \"{key}\"");
    let listed = format!("admins = [{first}]");
    applied(&mut world, 1, |toml| format!("{toml}{block}")).await;
    applied(&mut world, 0, without_ban).await;
    let promoted = |toml: &str| {
        assert!(toml.contains(&listed), "{toml}");
        toml.replace(&listed, &format!("admins = [{both}]"))
    };
    applied(&mut world, 0, promoted).await;
    world.stop().await;
}

/// By the file edited by hand on the machine of the server.
#[tokio::test]
async fn an_edited_file_is_told() {
    let (paths, admin) = (Paths::new(), Client::new());
    paths.write(&mirror_file(&admin, ""));
    let server = start_mirrored(&paths).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let before = paths.read();
    let key = Client::new().identity.public_key();
    paths.write(&(before.clone() + &ban_block(&key)));
    root.wait_for(is_members_changed).await;
    let page = bans_page(&mut root, None, None).await.unwrap();
    assert_eq!(page.rows[0].public_key, key);
    assert_eq!(page.rows[0].member, None);
    paths.write(&before);
    root.wait_for(is_members_changed).await;
    let page = bans_page(&mut root, None, None).await.unwrap();
    assert_eq!(page.total, 0);
    server.shutdown().await;
}

/// By the admin token: the new admin is among those told.
#[tokio::test]
async fn a_redeemed_token_is_told() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(WITH_VOICE), data.path()).await;
    let address = server.local_addr();
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let token = server.admin_token().unwrap();
    bob.ask(ClientMessage::RedeemAdminToken { token })
        .await
        .0
        .unwrap();
    bob.wait_for(is_members_changed).await;
    server.shutdown().await;
}

/// A banned member connected: `user_disconnected` first, then what changed.
#[tokio::test]
async fn a_ban_disconnects_before_it_is_told() {
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, WITH_VOICE);
    let mut world = World::open_with(config, admin_client, tempfile::tempdir().unwrap()).await;
    let mut bob = world.enter(&Client::new(), "bob", Status::Online).await;
    let bob_id = bob.user_id;
    heard(&mut world.admin).await;
    let (_, mut told) = world.admin.ask(ban(bob_id)).await;
    told.extend(heard(&mut world.admin).await);
    assert_eq!(told[0], disconnected(bob_id));
    assert_eq!((told.len(), changes(&told)), (3, 2), "{told:?}");
    let reason = |m: &ServerMessage| {
        matches!(
            m,
            ServerMessage::Disconnected {
                reason: DisconnectReason::Banned { .. }
            }
        )
    };
    bob.wait_for(reason).await;
    world.stop().await;
}
