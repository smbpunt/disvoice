//! Execution of a tool call on an [`AdminLink`]: one request to the
//! server, then its response or refusal turned into text for the LLM.

use std::time::{SystemTime, UNIX_EPOCH};

use disvoice_protocol::{CleanupAction, CleanupTarget, DeletionPolicy, Timestamp};
use serde_json::Value;

use super::call::ToolCall;
use super::describe::{self, ToolReply};
use super::explain;
use super::link::{AdminLink, LinkError, StorageLink};
use super::preview::cleanup_what;
use super::storage;
use super::users;

/// Executes a validated call.
pub async fn execute<L: AdminLink>(link: &mut L, call: ToolCall) -> ToolReply {
    // `list_users` names the member whose profile failed.
    if let ToolCall::ListUsers = call {
        return users::reply(link).await;
    }
    let tool = call.tool();
    match outcome(link, call).await {
        Ok(text) => ToolReply::Done(text),
        Err(error) => ToolReply::Refused(explain::failure(tool, &error, link.public_key())),
    }
}

/// One request to the server and its response in words; the error is
/// left to the caller to explain.
pub(crate) async fn outcome<L: AdminLink>(
    link: &mut L,
    call: ToolCall,
) -> Result<String, LinkError> {
    match call {
        ToolCall::ReadConfig => link
            .get_config()
            .await
            .map(|config| describe::config(&config)),
        ToolCall::PlanConfig {
            toml,
            base_revision,
        } => link
            .plan_config(toml, base_revision)
            .await
            .map(|plan| describe::plan(&plan)),
        ToolCall::ApplyConfig {
            toml,
            base_revision,
            deletions,
        } => link
            .apply_config(toml, base_revision, deletions)
            .await
            .map(|applied| describe::applied(&applied)),
        ToolCall::ListUsers => users::list(link).await.map_err(|failure| failure.error),
        ToolCall::Kick { user_id } => link.kick(user_id).await.map(|()| describe::kicked(user_id)),
        ToolCall::Ban { user_id, duration } => link
            .ban(user_id, duration)
            .await
            .map(|()| describe::banned(user_id, duration)),
        ToolCall::Unban { public_key } => link
            .unban(public_key)
            .await
            .map(|()| describe::unbanned(public_key)),
        ToolCall::ReadStorage => read_storage(link).await,
        ToolCall::PlanCleanup { target } => plan_cleanup(link, target).await,
        ToolCall::ApplyCleanup { target, deletions } => {
            apply_cleanup(link, target, deletions).await
        }
    }
}

// The storage figures are labelled with the channel names this session
// knows.

async fn read_storage<L: StorageLink>(link: &mut L) -> Result<String, LinkError> {
    let report = link.fetch_storage().await?;
    Ok(storage::storage(
        &report,
        &|id| link.channel_name(id),
        now(),
    ))
}

async fn plan_cleanup<L: StorageLink>(
    link: &mut L,
    target: CleanupAction,
) -> Result<String, LinkError> {
    let what = cleanup_what(link, target).await;
    let count = link.plan_cleanup(CleanupTarget::from(target)).await?;
    Ok(storage::planned(&what, count))
}

/// The file is looked up before it is deleted: afterwards, it is gone.
async fn apply_cleanup<L: StorageLink>(
    link: &mut L,
    target: CleanupAction,
    deletions: DeletionPolicy,
) -> Result<String, LinkError> {
    let what = cleanup_what(link, target).await;
    let count = link.apply_cleanup(target, deletions).await?;
    Ok(storage::cleaned(&what, count))
}

/// Current time, to give the age of the largest files.
fn now() -> Timestamp {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    Timestamp(i64::try_from(millis).unwrap_or(i64::MAX))
}

/// Validates then executes the call of tool `name` with the JSON
/// `arguments` received from the LLM; an invalid call does not reach the server.
pub async fn call_tool<L: AdminLink>(link: &mut L, name: &str, arguments: Value) -> ToolReply {
    match ToolCall::parse(name, arguments) {
        Ok(call) => execute(link, call).await,
        Err(error) => ToolReply::Refused(describe::invalid_call(&error)),
    }
}
