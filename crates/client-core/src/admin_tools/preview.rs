//! What a destructive call would do, told to a human before a
//! confirmation (F94, F262): the plan computed by the server, without the
//! instructions meant for the LLM. The bot shows it with its code.

use disvoice_protocol::{
    CleanupAction, CleanupCount, CleanupTarget, ConfigRevision, ConfigText, FileId, StoredFile,
};

use super::call::ToolCall;
use super::describe;
use super::execute::outcome;
use super::explain;
use super::human::{self, Refusal};
use super::link::{AdminLink, LinkError, StorageLink};
use super::spec::ToolName;
use super::storage;

/// Plan of a configuration, for a human.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigPreview {
    /// The configuration is already the server's: nothing to apply.
    Unchanged(String),
    /// What applying would change.
    Changes(String),
}

/// What a cleanup would remove, for a human.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupPreview {
    /// Messages, files and bytes, as the server counted them.
    pub count: CleanupCount,
    /// The cleanup and its count, in plain words.
    pub text: String,
}

impl CleanupPreview {
    /// Would nothing leave?
    pub fn is_empty(&self) -> bool {
        self.count == CleanupCount::default()
    }
}

/// Plan of `toml`; `Err`: the server refused it, explained.
pub async fn preview_config<L: AdminLink>(
    link: &mut L,
    toml: ConfigText,
    base_revision: ConfigRevision,
) -> Result<ConfigPreview, Refusal> {
    match link.plan_config(toml, base_revision).await {
        Ok(plan) if plan.changes.is_empty() => Ok(ConfigPreview::Unchanged(describe::plan(&plan))),
        Ok(plan) => Ok(ConfigPreview::Changes(describe::plan_lines(&plan))),
        Err(error) => Err(refused(ToolName::PlanConfig, &error, link)),
    }
}

/// What `target` would remove; `Err`: the server refused the plan,
/// explained.
pub async fn preview_cleanup<L: AdminLink>(
    link: &mut L,
    target: CleanupAction,
) -> Result<CleanupPreview, Refusal> {
    let what = cleanup_what(link, target).await;
    match link.plan_cleanup(CleanupTarget::from(target)).await {
        Ok(count) => Ok(CleanupPreview {
            count,
            text: storage::preview(&what, count),
        }),
        Err(error) => Err(refused(ToolName::PlanCleanup, &error, link)),
    }
}

/// The cleanup in plain words. A single file is named, with its channel
/// and author, when it is among the largest files of the storage view;
/// that lookup failing only leaves it unnamed.
pub(crate) async fn cleanup_what<L: StorageLink>(link: &mut L, target: CleanupAction) -> String {
    let file = match target {
        CleanupAction::File { file_id } => known_file(link, file_id).await,
        CleanupAction::ChannelMessages { .. }
        | CleanupAction::ChannelFiles { .. }
        | CleanupAction::FilesOlderThan { .. }
        | CleanupAction::DirectMessagesOlderThan { .. } => None,
    };
    storage::target_text(target, &|id| link.channel_name(id), file.as_ref())
}

async fn known_file<L: StorageLink>(link: &mut L, file_id: FileId) -> Option<StoredFile> {
    let report = link.fetch_storage().await.ok()?;
    report
        .largest
        .into_iter()
        .find(|file| file.file_id == file_id)
}

/// Executes a call an admin confirmed: its result, or its refusal told to
/// the admins as well as to the LLM.
pub async fn execute_confirmed<L: AdminLink>(
    link: &mut L,
    call: ToolCall,
) -> Result<String, Refusal> {
    let tool = call.tool();
    match outcome(link, call).await {
        Ok(text) => Ok(text),
        Err(error) => Err(refused(tool, &error, link)),
    }
}

fn refused<L: AdminLink>(tool: ToolName, error: &LinkError, link: &L) -> Refusal {
    Refusal {
        for_llm: explain::failure(tool, error, link.public_key()),
        for_admins: human::for_admins(error),
    }
}
