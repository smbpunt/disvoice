//! Role table: a member receives `forbidden` on each action
//! reserved to admins, without effect on the server.

mod common;
mod support;

use common::settings::{Whom, allow};
use common::{Client, config_with_admin, start_server};
use disvoice_client_core::Connection;
use disvoice_client_core::Role;
use disvoice_protocol::{
    BanDuration, Bitrate, CategoryId, CategoryName, ChannelAction, ChannelName, ChannelType,
    ConfigRevision, ConfigText, DeletionPolicy, ErrorCode, HistoryMode, MessageBody, Position,
    PublicKey, ServerMessage, ServerMute, ServerName, ServerPassword, SettingValue,
};
use support::{rejection, wait_for};

const LAYOUT: &str = "[[channels]]\nname = \"vocal\"\ntype = \"voice\"\n\
                      [[categories]]\nname = \"Jeux\"";

/// Any TOML: the refusal precedes any parsing.
fn config_text() -> ConfigText {
    ConfigText::new("config_version = 3\n").unwrap()
}

/// Any revision.
fn revision() -> ConfigRevision {
    ConfigRevision::from_bytes([0; 32])
}

/// Each admin action, attempted by `member`; returns the refusals received.
async fn try_every_admin_action(
    member: &mut Connection,
    admin: &Connection,
    admin_key: PublicKey,
) -> Vec<ErrorCode> {
    let server = &admin.welcome().server;
    let channel = server.channels[0].id;
    let category: CategoryId = server.categories[0].id;
    let target = admin.welcome().user_id;
    let name = || ChannelName::new("x").unwrap();
    let category_name = || CategoryName::new("x").unwrap();
    vec![
        rejection(member.create_category(category_name()).await),
        rejection(member.rename_category(category, category_name()).await),
        rejection(member.move_category(category, Position(0)).await),
        rejection(member.delete_category(category).await),
        rejection(member.create_channel(None, name(), ChannelType::Text).await),
        rejection(member.rename_channel(channel, name()).await),
        rejection(member.move_channel(channel, None, Position(0)).await),
        rejection(member.delete_channel(channel).await),
        rejection(
            member
                .set_channel_setting(
                    channel,
                    SettingValue::Bitrate {
                        bitrate: Bitrate::DEFAULT,
                    },
                )
                .await,
        ),
        // V1.1: history and access of a channel (F57, F73), configuration
        // (F87 to F89), unban (F90).
        rejection(
            member
                .set_channel_setting(
                    channel,
                    SettingValue::History {
                        history: HistoryMode::Full,
                    },
                )
                .await,
        ),
        rejection(
            member
                .set_channel_setting(channel, allow(ChannelAction::View, Whom::Admins))
                .await,
        ),
        rejection(member.get_config().await),
        rejection(member.plan_config(config_text(), revision()).await),
        rejection(
            member
                .apply_config(config_text(), revision(), DeletionPolicy::Allow)
                .await,
        ),
        rejection(member.kick(target).await),
        rejection(member.ban(target, BanDuration::Permanent).await),
        rejection(member.unban(admin_key).await),
        rejection(member.set_role(target, Role::Member).await),
        rejection(member.set_role(member.welcome().user_id, Role::Admin).await),
        rejection(member.set_server_name(ServerName::new("x").unwrap()).await),
        rejection(
            member
                .set_server_password(Some(ServerPassword::new("x").unwrap()))
                .await,
        ),
        rejection(member.set_server_password(None).await),
        // V1.2: voice moderation (F108, F110, F111), sharing right
        // (F119), stop of another's share (F124).
        rejection(member.server_mute(target, ServerMute::Muted).await),
        rejection(member.move_voice(target, channel).await),
        rejection(member.remove_from_voice(target).await),
        rejection(
            member
                .set_channel_setting(channel, allow(ChannelAction::Share, Whom::Admins))
                .await,
        ),
        rejection(member.stop_share(target).await),
    ]
}

#[tokio::test]
async fn member_is_forbidden_every_admin_action() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, LAYOUT), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let member_client = Client::new();
    let mut member = member_client
        .connect(server.local_addr(), "membre", None)
        .await
        .unwrap();
    let before = member.welcome().server.clone();

    let key = admin.identity.public_key();
    let refusals = try_every_admin_action(&mut member, &chief, key).await;
    assert_eq!(refusals.len(), 27);
    assert!(
        refusals.iter().all(|code| *code == ErrorCode::Forbidden),
        "{refusals:?}"
    );

    // Deleting or editing another's message: forbidden too.
    let channel = chief.welcome().server.channels[0].id;
    chief
        .send_message(channel, MessageBody::new("de l'admin").unwrap())
        .await
        .unwrap();
    let created = wait_for(&mut member, |m| {
        matches!(m, ServerMessage::MessageCreated { .. })
    })
    .await;
    let ServerMessage::MessageCreated { message } = created else {
        unreachable!()
    };
    let forbidden = ErrorCode::Forbidden;
    assert_eq!(
        rejection(member.delete_message(message.id).await),
        forbidden
    );
    let edit = member.edit_message(message.id, MessageBody::new("non").unwrap());
    assert_eq!(rejection(edit.await), forbidden);

    // Nothing changed, and the member is still connected and a member.
    member.close().await.unwrap();
    let again = member_client
        .connect(server.local_addr(), "membre", None)
        .await
        .unwrap();
    assert_eq!(again.welcome().role(), Role::Member);
    let after = &again.welcome().server;
    assert_eq!(after.channels, before.channels);
    assert_eq!(after.categories, before.categories);
    assert_eq!(after.name, before.name);
    chief.close().await.unwrap();
    server.shutdown().await;
}
