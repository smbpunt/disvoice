//! Conversations (F315 to F340): direct messages between two members and
//! groups, opened, created, managed, left, hidden and listed; "typing" and
//! read receipts; the members most written to (`direct_peers`); blocking,
//! the refusal of the direct messages, the member search, a banned member,
//! the switches of the server. Their chat goes through `chat`, with the
//! `ChannelId` of the conversation. The rights are decided by
//! `rights::direct`, who receives what by `rules`; the storage types are in
//! `store`. Nothing of a conversation (text, file name, name,
//! participants) is ever written to the log, nor who blocked whom.

mod activity;
mod bans;
mod blocking;
mod features;
mod groups;
mod list;
mod members;
mod open;
mod peers;
mod reach;
mod rules;
mod search;
mod store;
mod updates;
mod view;

use disvoice_protocol::{
    ChannelId, DirectEvent, DirectRequest, ErrorCode, RequestId, Role, ServerMessage, UserId,
};

pub(crate) use activity::{publish_kept_reads, publish_reads};
pub(crate) use bans::{banned, unbanned};
pub(crate) use blocking::welcome_parts;
pub(crate) use features::{DirectFeaturesWriter, publish_features};
pub(crate) use list::{announce_opened, unread_for};
pub(crate) use peers::peers_for;
pub(crate) use reach::availability;
pub(crate) use rules::{Candidate, Pair, readers};
pub(crate) use store::{ConversationRow, Head, MemberRow};

use crate::chat::ChannelLookup;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::direct;
use crate::server_info::{DirectFeatures, SettingsStore};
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
        DirectRequest::BlockUser { user_id } => blocking::block(context, caller, user_id).await,
        DirectRequest::UnblockUser { user_id } => blocking::unblock(context, caller, user_id).await,
        DirectRequest::FetchBlocked => blocking::fetch(context, caller, request_id).await,
        DirectRequest::SetDirectPolicy { policy } => {
            blocking::set_policy(context, caller, policy).await
        }
        DirectRequest::SearchMembers { query } => {
            search::search(context, caller, request_id, query).await
        }
        // Carried by protocol 9, served outside the conversations.
        DirectRequest::SetServerPhoto { upload_id } => {
            crate::server_photo::set(context, caller, upload_id).await
        }
        DirectRequest::RemoveServerPhoto => crate::server_photo::remove(context, caller).await,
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

/// The head of conversation `channel`, which `user` takes part in
/// (`not_found` otherwise, F330) and whose kind the server switches on
/// (F340).
fn usable(db: &SqliteStore, channel: ChannelId, user: UserId) -> Result<Head, DirectError> {
    participant(db, channel, user)?;
    let head = db.head(channel)?.ok_or(DirectError::NotFound)?;
    direct::enabled(features(db)?, head.kind)?;
    Ok(head)
}

/// Switches of the server (F340, F367), read at each request: they change
/// live.
fn features(db: &SqliteStore) -> Result<DirectFeatures, DirectError> {
    Ok(db.server_settings()?.direct)
}

/// Role of the caller at the moment of the request, as the registry knows
/// it: an admin passes the refusal of the direct messages (F339).
async fn current_role(context: &Context, caller: Caller) -> Result<Role, ErrorCode> {
    Ok(crate::chat::viewer_of(context, caller).await?.role)
}
