//! Tableau des rôles : un membre reçoit `forbidden` sur chaque action
//! réservée aux admins, sans effet sur le serveur.

mod common;
mod support;

use common::{Client, config_with_admin, start_server};
use disvoice_client_core::Connection;
use disvoice_protocol::{
    BanDuration, Bitrate, CategoryId, CategoryName, ChannelName, ChannelType, ErrorCode,
    MessageBody, Position, PublicKey, Role, ServerMessage, ServerName, ServerPassword,
};
use support::{rejection, wait_for};

const LAYOUT: &str = "[[channels]]\nname = \"vocal\"\ntype = \"voice\"\n\
                      [[categories]]\nname = \"Jeux\"";

/// Chaque action d'admin, tentée par `member` ; rend les refus reçus.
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
        rejection(member.set_channel_bitrate(channel, Bitrate::DEFAULT).await),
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

    let key = admin.identity.public_key();
    let refusals = try_every_admin_action(&mut member, &chief, key).await;
    assert_eq!(refusals.len(), 17);
    assert!(
        refusals.iter().all(|code| *code == ErrorCode::Forbidden),
        "{refusals:?}"
    );

    // Supprimer ou modifier le message d'un autre : interdit aussi.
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

    // Rien n'a changé, et le membre est toujours connecté et membre.
    member.close().await.unwrap();
    let again = member_client
        .connect(server.local_addr(), "membre", None)
        .await
        .unwrap();
    assert_eq!(again.welcome().role, Role::Member);
    assert_eq!(
        again.welcome().server.channels,
        chief.welcome().server.channels
    );
    assert_eq!(
        again.welcome().server.categories,
        chief.welcome().server.categories
    );
    assert_eq!(again.welcome().server.name, chief.welcome().server.name);
    chief.close().await.unwrap();
    server.shutdown().await;
}
