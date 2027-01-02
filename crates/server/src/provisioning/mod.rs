//! Complete server configuration (F83, F84, F87 to F89): read the state
//! as TOML, plan a TOML without modifying anything, apply it entirely or
//! not at all.
//!
//! The engine is `crate::config` (parsing, difference, plan, revision); this
//! module links it to the database (`state`, `apply`, `backup`) and to the sessions
//! (`effects`). Two entry doors: the protocol requests
//! (`requests`, authorized by `Action::ManageConfig`) and the mirror file
//! (`apply_changes`, changes already computed).

mod apply;
mod backup;
mod describe;
mod effects;
mod exposure;
mod quota_lock;
mod requests;
mod seed;
mod state;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use disvoice_protocol::{
    ChangeAction, ConfigChange, ConfigText, DeletionPolicy, ErrorCode, Timestamp, ValidationError,
};

pub(crate) use apply::{Atomic, ConfigWriter, Stamp};
pub(crate) use backup::{BackupError, Snapshot, back_up, file_names, free_path, moment};
pub(crate) use effects::Effects;
pub(crate) use effects::publish;
pub(crate) use quota_lock::check_total_quota;
pub(crate) use requests::{apply_config, get_config, plan_config};
pub(crate) use seed::seed_and_apply;
pub(crate) use state::{ConfigStateStore, read_state};

use crate::config::{
    Change, ConfigDocument, ConfigRevision, Element, NetworkConfig, ParseError, Plan, PlanError,
    RoleAt, ServerFacts, locate, parse, rebase, render, since,
};
use crate::files::TotalQuota;
use crate::net::internal;
use crate::storage::StoreError;
use apply::ApplyError;
use describe::describe;
use exposure::exposures;
use state::StoreFacts;

/// Folder of the backups, in the data folder.
pub(crate) const BACKUP_DIR: &str = "backups";

/// Revision as it travels in the protocol.
type WireRevision = disvoice_protocol::ConfigRevision;

/// Refused TOML: its line if known, and the plain reason (F82).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) struct InvalidConfig {
    /// Line concerned.
    pub(crate) line: Option<u32>,
    /// Reason in plain language.
    pub(crate) message: String,
}

impl std::fmt::Display for InvalidConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(line) => write!(f, "ligne {line} : {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

/// Refusal or failure of a configuration.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ProvisioningError {
    /// TOML refused, with its line if known.
    #[error("invalid configuration: {message}")]
    Invalid {
        /// Line concerned.
        line: Option<u32>,
        /// Reason in plain language.
        message: String,
    },
    /// The state changed since the base revision; here is the current one.
    #[error("stale revision, current revision {0}")]
    Conflict(ConfigRevision),
    /// The plan deletes something and deletions are refused.
    #[error("deletions refused")]
    DeletionsNotAllowed,
    /// The current configuration does not fit in a `ConfigText`.
    #[error("configuration too large")]
    TooLarge,
    /// A change summary goes out of the protocol bounds.
    #[error("invalid change summary: {0}")]
    Summary(#[from] ValidationError),
    /// Failure during the application, transaction cancelled.
    #[error(transparent)]
    Apply(#[from] ApplyError),
    /// Backup impossible, nothing is applied.
    #[error(transparent)]
    Backup(#[from] BackupError),
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<InvalidConfig> for ProvisioningError {
    fn from(InvalidConfig { line, message }: InvalidConfig) -> Self {
        ProvisioningError::Invalid { line, message }
    }
}

impl From<ProvisioningError> for ErrorCode {
    fn from(error: ProvisioningError) -> Self {
        match error {
            ProvisioningError::Invalid { line, message } => {
                ErrorCode::InvalidConfig { line, message }
            }
            ProvisioningError::Conflict(revision) => ErrorCode::ConfigConflict {
                revision: revision.into(),
            },
            ProvisioningError::DeletionsNotAllowed => ErrorCode::DeletionsNotAllowed,
            ProvisioningError::TooLarge => ErrorCode::ConfigTooLarge,
            error @ (ProvisioningError::Summary(_)
            | ProvisioningError::Apply(_)
            | ProvisioningError::Backup(_)
            | ProvisioningError::Store(_)) => internal(error),
        }
    }
}

/// A TOML planned on the current state.
#[derive(Debug)]
pub(crate) struct Planned {
    /// Revision of the state the plan is about.
    pub(crate) revision: ConfigRevision,
    /// Wanted document.
    pub(crate) target: ConfigDocument,
    /// Validated changes.
    pub(crate) plan: Plan,
    /// Changes as sent to the client.
    pub(crate) changes: Vec<ConfigChange>,
}

/// An application request.
#[derive(Debug, Clone)]
pub(crate) struct ApplyRequest {
    /// Wanted TOML.
    pub(crate) text: String,
    /// Revision on which the TOML was written.
    pub(crate) base: WireRevision,
    /// Deletions accepted or not (F89).
    pub(crate) deletions: DeletionPolicy,
    /// Who sets the total quota (F271).
    pub(crate) total_quota: TotalQuota,
    /// Date and author.
    pub(crate) stamp: Stamp,
    /// Folder of the backups.
    pub(crate) backup_dir: PathBuf,
}

/// Result of a successful application.
#[derive(Debug)]
pub(crate) struct Outcome {
    /// New revision.
    pub(crate) revision: ConfigRevision,
    /// Applied changes.
    pub(crate) changes: Vec<ConfigChange>,
    /// What must be announced to the sessions.
    pub(crate) effects: Effects,
    /// Text of the plan, for the logs.
    pub(crate) summary: String,
}

/// Current configuration, as commented TOML, and its revision. Without the
/// comments if the commented file exceeds the size of a `ConfigText`.
pub(crate) fn current_config<S: ConfigStateStore>(
    store: &S,
    network: &NetworkConfig,
) -> Result<(ConfigText, ConfigRevision), ProvisioningError> {
    let document = read_state(store, network)?;
    let text = ConfigText::new(render(&document))
        .or_else(|_| ConfigText::new(crate::config::canonical(&document)))
        .map_err(|_| ProvisioningError::TooLarge)?;
    Ok((text, ConfigRevision::of(&document)))
}

/// Parses a TOML; the error carries its line (F82).
pub(crate) fn parse_text(text: &str) -> Result<ConfigDocument, InvalidConfig> {
    Ok(parse(text)?)
}

/// Plans `target`, read from `text`, on `current`, without modifying anything;
/// a refusal is located in the text when it targets an element.
pub(crate) fn plan_for(
    current: &ConfigDocument,
    target: &ConfigDocument,
    text: &str,
    facts: &dyn ServerFacts,
) -> Result<Plan, InvalidConfig> {
    Plan::new(current, target, facts).map_err(|error| refused_plan(text, error))
}

/// Plan leading the current state to `text` at `now`, without modifying
/// anything. Refused if the state changed since `base`, if the TOML
/// touches `[network]` or the total quota set by the environment (F271).
pub(crate) fn plan_text<S: ConfigStateStore>(
    store: &S,
    (network, total_quota): (&NetworkConfig, TotalQuota),
    text: &str,
    base: WireRevision,
    now: Timestamp,
) -> Result<Planned, ProvisioningError> {
    let target = parse_text(text)?;
    let current = read_state(store, network)?;
    let revision = ConfigRevision::of(&current);
    if WireRevision::from(revision) != base {
        return Err(ProvisioningError::Conflict(revision));
    }
    let facts = StoreFacts::read(store, (&current, &target), now)?;
    let plan = plan_for(&current, &target, text, &facts)?;
    check_total_quota(plan.changes(), total_quota)?;
    let mut changes = describe(&plan, &current)?;
    changes.extend(exposures(store, &target)?);
    if changes
        .iter()
        .any(|change| change.action == ChangeAction::Restart)
    {
        return Err(ProvisioningError::Invalid {
            line: None,
            message: NETWORK_READ_ONLY.to_owned(),
        });
    }
    Ok(Planned {
        revision,
        target,
        plan,
        changes,
    })
}

const NETWORK_READ_ONLY: &str = "la section [network] ne se change pas par le protocole : la \
     modifier dans le fichier du serveur, elle sera lue au prochain redémarrage";

/// Plans then applies `request` in one transaction, after a
/// backup if there are deletions. The revision is checked before
/// any write; nothing is written if anything fails.
pub(crate) fn apply_text<S>(
    store: &mut S,
    network: &NetworkConfig,
    request: &ApplyRequest,
) -> Result<Outcome, ProvisioningError>
where
    S: ConfigStateStore + ConfigWriter + Atomic + Snapshot,
{
    let now = request.stamp.now;
    let planned = plan_text(
        store,
        (network, request.total_quota),
        &request.text,
        request.base,
        now,
    )?;
    let deletes = |change: &ConfigChange| change.action == ChangeAction::Delete;
    match request.deletions {
        DeletionPolicy::Refuse if planned.changes.iter().any(deletes) => {
            return Err(ProvisioningError::DeletionsNotAllowed);
        }
        DeletionPolicy::Refuse | DeletionPolicy::Allow => {}
    }
    let effects = execute(
        store,
        &planned.plan,
        &planned.target,
        request.stamp,
        &request.backup_dir,
    )?;
    Ok(Outcome {
        revision: ConfigRevision::of(&read_state(store, network)?),
        changes: planned.changes,
        effects,
        summary: planned.plan.text(),
    })
}

/// Mirror file changes applied: plan text and effects.
#[derive(Debug)]
pub(crate) struct FileApplied {
    /// Text of the plan, for the logs.
    pub(crate) summary: String,
    /// What must be announced to the sessions.
    pub(crate) effects: Effects,
}

/// Applies to the current state the changes of the mirror file since `synced`,
/// its last synchronized version (F81), or what `sift` leaves of them, next to
/// the current state (F629).
pub(crate) fn apply_file<S>(
    store: &mut S,
    (synced, file): (&ConfigDocument, &ConfigDocument),
    sift: impl FnOnce(Vec<Change>, &ConfigDocument) -> Result<Vec<Change>, InvalidConfig>,
    stamp: Stamp,
    backup_dir: &std::path::Path,
) -> Result<FileApplied, ProvisioningError>
where
    S: ConfigStateStore + ConfigWriter + Atomic + Snapshot,
{
    let network = file.network();
    let state = read_state(store, network)?;
    let changes = since((synced, file), &state).map_err(conflict)?;
    let changes = sift(changes, &state)?;
    apply_changes(store, network, &changes, stamp, backup_dir)
}

/// Applies already computed changes to the current state. The state is
/// read with the network of the file, which therefore never changes here (F79). What
/// the clients changed in the meantime stays; a change that targets a
/// vanished element is refused entirely.
pub(crate) fn apply_changes<S>(
    store: &mut S,
    network: &NetworkConfig,
    changes: &[Change],
    stamp: Stamp,
    backup_dir: &std::path::Path,
) -> Result<FileApplied, ProvisioningError>
where
    S: ConfigStateStore + ConfigWriter + Atomic + Snapshot,
{
    let (plan, target) = plan_changes(store, network, changes, stamp.now)?;
    let effects = execute(store, &plan, &target, stamp, backup_dir)?;
    Ok(FileApplied {
        summary: plan.text(),
        effects,
    })
}

/// Plan of the file changes rebased on the current state, and the
/// targeted state.
fn plan_changes<S: ConfigStateStore>(
    store: &S,
    network: &NetworkConfig,
    changes: &[Change],
    now: Timestamp,
) -> Result<(Plan, ConfigDocument), ProvisioningError> {
    let current = read_state(store, network)?;
    let target = rebase(&current, changes).map_err(conflict)?;
    let facts = StoreFacts::read(store, (&current, &target), now)?;
    let plan = Plan::new(&current, &target, &facts).map_err(conflict)?;
    Ok((plan, target))
}

/// Backs up if there is data loss, then applies in one
/// transaction.
fn execute<S>(
    store: &mut S,
    plan: &Plan,
    target: &ConfigDocument,
    stamp: Stamp,
    backup_dir: &std::path::Path,
) -> Result<Effects, ProvisioningError>
where
    S: ConfigWriter + Atomic + Snapshot,
{
    if plan.changes().is_empty() {
        return Ok(Effects::default());
    }
    // Two intended notions: any deletion (admin, ban included)
    // requires agreement through the protocol (F89); only data loss
    // (channel, category, shortened retention) justifies a backup (F84,
    // decision T9).
    if plan.has_deletions() {
        back_up(store, backup_dir, stamp.now)?;
    }
    Ok(store.atomically(|store| apply::apply(store, plan, target, stamp))?)
}

/// File changes not applicable to the current state.
fn conflict(error: impl std::fmt::Display) -> ProvisioningError {
    ProvisioningError::Invalid {
        line: None,
        message: format!("en conflit avec l'état du serveur : {error}"),
    }
}

/// Parsing error: line, reason and column.
impl From<ParseError> for InvalidConfig {
    fn from(error: ParseError) -> Self {
        InvalidConfig {
            line: u32::try_from(error.location.line).ok(),
            message: format!("{} (colonne {})", error.problem, error.location.column),
        }
    }
}

/// Plan refused, located in the text when it targets an element.
fn refused_plan(text: &str, error: PlanError) -> InvalidConfig {
    let element = match &error {
        PlanError::UnknownChannelId(id) | PlanError::ChannelTypeChanged(id) => {
            Some(Element::Channel(*id))
        }
        PlanError::UnknownCategoryId(id) => Some(Element::Category(*id)),
        PlanError::UnknownRoleId(id) | PlanError::RoleKindChanged(id) => {
            Some(Element::Role(RoleAt::Id(*id)))
        }
        PlanError::LastAdminRemoved => None,
    };
    let line = element
        .and_then(|element| locate(text, &element, 0))
        .and_then(|location| u32::try_from(location.line).ok());
    InvalidConfig {
        line,
        message: error.to_string(),
    }
}
