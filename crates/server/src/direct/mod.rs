//! Conversations (F315 to F330): direct messages between two members,
//! opened, hidden and listed; their chat goes through `chat`, with the
//! `ChannelId` of the conversation. The rights are decided by
//! `rights::direct`, who receives what by `rules`; the storage traits are
//! in `store`. Nothing of a conversation (text, file name, participants) is
//! ever written to the log.

mod list;
mod open;
mod rules;
mod store;
mod view;

use disvoice_protocol::{DirectEvent, DirectRequest, ErrorCode, RequestId, ServerMessage, UserId};

pub(crate) use list::{announce_opened, unread_for};
pub(crate) use rules::{Pair, readers};
pub(crate) use store::ConversationRow;

use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::storage::SqliteStore;
use store::DirectError;

/// Handles a request of protocol 9. Exhaustive and without wildcard: a new
/// request forces a decision here.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    request: DirectRequest,
) -> Result<(), ErrorCode> {
    match request {
        DirectRequest::OpenDirect { user_id } => {
            open::open_direct(context, caller, request_id, user_id).await
        }
        DirectRequest::HideConversation { channel_id } => {
            open::hide(context, caller, channel_id).await
        }
        DirectRequest::FetchConversations { before } => {
            list::fetch(context, caller, request_id, before).await
        }
        // Provisional (T120): groups and "typing" come with T122; blocking,
        // the direct message policy and the member search with T124; the
        // picture of the server with T128.
        DirectRequest::CreateGroup { .. }
        | DirectRequest::AddParticipant { .. }
        | DirectRequest::RemoveParticipant { .. }
        | DirectRequest::RenameConversation { .. }
        | DirectRequest::LeaveConversation { .. }
        | DirectRequest::Typing { .. }
        | DirectRequest::BlockUser { .. }
        | DirectRequest::UnblockUser { .. }
        | DirectRequest::FetchBlocked
        | DirectRequest::SetDirectPolicy { .. }
        | DirectRequest::SearchMembers { .. }
        | DirectRequest::SetServerPhoto { .. }
        | DirectRequest::RemoveServerPhoto => Err(ErrorCode::InvalidState),
    }
}

/// Runs a job on the database thread.
async fn run<R, F>(context: &Context, job: F) -> Result<R, ErrorCode>
where
    R: Send + 'static,
    F: FnOnce(&mut SqliteStore) -> Result<R, DirectError> + Send + 'static,
{
    context
        .database
        .call(job)
        .await
        .map_err(internal)?
        .map_err(ErrorCode::from)
}

/// Sends an event of protocol 9 to the session of `user` alone.
async fn send_to(context: &Context, user: UserId, event: DirectEvent) -> Result<(), ErrorCode> {
    let message = ServerMessage::Direct(event);
    context.hub.send_to(user, message).await.map_err(internal)
}
