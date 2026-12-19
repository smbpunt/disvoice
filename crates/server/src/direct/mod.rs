//! Conversations (F315 to F330): direct messages between two members and
//! groups, opened, created, managed, left, hidden and listed; "typing" and
//! read receipts. Their chat goes through `chat`, with the `ChannelId` of
//! the conversation. The rights are decided by `rights::direct`, who
//! receives what by `rules`; the storage types are in `store`. Nothing of a
//! conversation (text, file name, name, participants) is ever written to
//! the log.

mod activity;
mod groups;
mod list;
mod members;
mod open;
mod rules;
mod store;
mod updates;
mod view;

use disvoice_protocol::{
    ChannelId, DirectEvent, DirectRequest, ErrorCode, RequestId, ServerMessage, UserId,
};

pub(crate) use activity::{publish_kept_reads, publish_reads};
pub(crate) use list::{announce_opened, unread_for};
pub(crate) use rules::{Candidate, Pair, readers};
pub(crate) use store::{ConversationRow, Head};

use crate::chat::ChannelLookup;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::direct;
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
        DirectRequest::CreateGroup { user_ids, name } => {
            groups::create(context, caller, request_id, (user_ids, name)).await
        }
        DirectRequest::AddParticipant {
            channel_id,
            user_id,
        } => members::add(context, caller, channel_id, user_id).await,
        DirectRequest::RemoveParticipant {
            channel_id,
            user_id,
        } => members::remove(context, caller, channel_id, user_id).await,
        DirectRequest::RenameConversation { channel_id, name } => {
            groups::rename(context, caller, channel_id, name).await
        }
        DirectRequest::LeaveConversation { channel_id } => {
            members::leave(context, caller, channel_id).await
        }
        DirectRequest::Typing { channel_id } => activity::typing(context, caller, channel_id).await,
        // Provisional (T122): blocking, the direct message policy and the
        // member search come with T124; the picture of the server with
        // T128.
        DirectRequest::BlockUser { .. }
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

/// Checks that `user` takes part in conversation `channel`: anyone else,
/// admin included, gets the answer of an unknown identifier (F330).
fn participant(db: &SqliteStore, channel: ChannelId, user: UserId) -> Result<(), DirectError> {
    direct::policy(db.seat(channel, user)?).ok_or(DirectError::NotFound)?;
    Ok(())
}
