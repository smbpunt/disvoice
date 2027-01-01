//! Tools for the tests of the roles (F592 to F598): members whose only role
//! gives them chosen rights, and what is done against someone.

#![allow(dead_code)]

use disvoice_protocol::{
    BanDuration, ClientMessage, ErrorCode, MessageId, ProfileRequest, RoleId, RoleRequest,
    ServerMessage, ServerMute, ServerRight, Status, UserId,
};

use crate::common::Client;
use crate::common::roles::{MEMBER, grant, new_role, role_id};
use crate::files_common::Session;
use crate::last_seen_common::World;
use crate::profile_common::nickname;

/// First role that the admins create on a new server.
pub const FIRST_CREATED: u64 = MEMBER + 1;

impl World {
    /// A new member whose only role is the next one, `role`, which gives these
    /// rights.
    pub async fn holder(&mut self, role: u64, rights: &[ServerRight]) -> Session {
        self.holder_as(role, rights, Status::Online).await
    }

    /// Same, connected with this status.
    pub async fn holder_as(
        &mut self,
        role: u64,
        rights: &[ServerRight],
        status: Status,
    ) -> Session {
        let name = format!("holder{role}");
        let session = self.enter(&Client::new(), &name, status).await;
        for request in new_role(role, rights) {
            self.does(request).await;
        }
        self.does(grant(session.user_id, role)).await;
        session
    }

    /// The admin does this.
    pub async fn does(&mut self, request: ClientMessage) {
        let answer = self.admin.ask(request.clone()).await.0;
        assert_eq!(answer, Ok(()), "{request:?}");
    }
}

/// Request that takes this role back.
pub fn revoke(user_id: UserId, role: u64) -> ClientMessage {
    let role_id = role_id(role);
    ClientMessage::Roles(RoleRequest::RevokeRole { user_id, role_id })
}

/// Request that changes the parent of a role.
pub fn set_parent(role: RoleId, parent: RoleId) -> ClientMessage {
    ClientMessage::Roles(RoleRequest::SetRoleParent {
        role_id: role,
        parent_id: parent,
        confirmed: None,
    })
}

/// What is done against someone wherever they are, with the right it needs;
/// `message_id` is one of theirs, and `role` one that gives nothing.
pub fn gestures(
    (user_id, message_id): (UserId, MessageId),
    role: u64,
) -> Vec<(ServerRight, ClientMessage)> {
    let (members, voice) = (ServerRight::ManageMembers, ServerRight::ModerateVoice);
    let rename = ProfileRequest::SetNickname {
        user_id,
        nickname: nickname("autre"),
    };
    let ban = ClientMessage::Ban {
        user_id,
        duration: BanDuration::Permanent,
    };
    let mute = ClientMessage::ServerMute {
        user_id,
        state: ServerMute::Muted,
    };
    let delete = ClientMessage::DeleteMessage { message_id };
    vec![
        (members, ClientMessage::Profile(rename)),
        (members, ClientMessage::Kick { user_id }),
        (members, ban),
        (voice, mute),
        (voice, ClientMessage::RemoveFromVoice { user_id }),
        (ServerRight::ModerateMessages, delete),
        (ServerRight::GiveRoles, grant(user_id, role)),
        (ServerRight::GiveRoles, revoke(user_id, role)),
    ]
}

/// The answers to these requests.
pub async fn answers(
    session: &mut Session,
    requests: impl IntoIterator<Item = ClientMessage>,
) -> Vec<Result<(), ErrorCode>> {
    let mut answers = Vec::new();
    for request in requests {
        answers.push(session.ask(request).await.0);
    }
    answers
}

/// What these messages tell of the roles, in order.
pub fn told_of_roles(messages: Vec<ServerMessage>) -> Vec<ServerMessage> {
    let mut told = messages;
    told.retain(|message| matches!(message, ServerMessage::Roles(_)));
    told
}
