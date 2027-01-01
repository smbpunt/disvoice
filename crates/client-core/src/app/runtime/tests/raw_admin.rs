//! An admin connected directly to the server, beside the application, for the
//! settings that its administration page does not have yet: who may do what in a channel (T276).

use disvoice_protocol::{
    ChannelAction, ChannelId, ClientMessage, RoleId, RoleIds, ServerMessage, SettingValue,
    SettingsRequest, SettingsScope,
};
use disvoice_server::RunningServer;

use super::admin::member_id;
use super::profile::reader;
use super::{Client, WAIT};
use crate::app::intent::{AdminIntent, AdminMemberIntent, Intent};
use crate::connection::Connection;
use crate::state::Role;

/// « Tout le monde », the role that everyone has.
const EVERYONE: u64 = 3;

/// Is this action of the channel for everyone, or for the admins alone?
pub(super) fn listing(channel_id: ChannelId, action: ChannelAction, open: bool) -> ClientMessage {
    let everyone = RoleId::new(EVERYONE).expect("role");
    let roles = RoleIds::new(open.then_some(everyone).into_iter().collect());
    let roles = roles.expect("list of roles");
    ClientMessage::Settings(SettingsRequest::SetSetting {
        scope: SettingsScope::Channel { channel_id },
        value: SettingValue::Allowed { action, roles },
        confirmed: None,
    })
}

/// This admin.
pub(super) struct RawAdmin {
    connection: Connection,
    _identity: tempfile::TempDir,
}

impl RawAdmin {
    /// Connects, and is named admin by an admin of the application.
    pub(super) async fn named_by(first: &mut Client, server: &RunningServer) -> Self {
        let (connection, identity) = reader(server).await;
        let id = member_id(first, "lecteur").await;
        first.send(Intent::Admin(AdminIntent::Members(
            AdminMemberIntent::SetRole(id, Role::Admin),
        )));
        let mut named = Self {
            connection,
            _identity: identity,
        };
        named
            .sees(|message| matches!(message, ServerMessage::Roles(_)))
            .await;
        named
    }

    /// Connects, and becomes the first admin with the token of the server.
    pub(super) async fn by_token(server: &RunningServer) -> Self {
        let (connection, identity) = reader(server).await;
        let mut named = Self {
            connection,
            _identity: identity,
        };
        let token = server.admin_token().expect("first-start token");
        named.asks(ClientMessage::RedeemAdminToken { token }).await;
        named
    }

    /// Sends a request, and waits for the server to accept it.
    pub(super) async fn asks(&mut self, message: ClientMessage) {
        let id = self.connection.send(message).await.expect("sent");
        self.sees(|reply| match reply {
            ServerMessage::Ack { request_id } => *request_id == id,
            ServerMessage::Error { .. } => panic!("refused: {reply:?}"),
            _ => false,
        })
        .await;
    }

    async fn sees(&mut self, wanted: impl Fn(&ServerMessage) -> bool) {
        let reading = async {
            loop {
                let message = self.connection.next_message().await.expect("message");
                if wanted(&message) {
                    return;
                }
            }
        };
        let read = tokio::time::timeout(WAIT, reading).await;
        read.expect("message never received by the admin");
    }
}
