//! Changes of a plan as sent to the client: kind and sentence.

use disvoice_protocol::{ChangeAction, ChangeSummary, ConfigChange, ValidationError};

use crate::config::{Change, ConfigDocument, Plan, RoleChange};

/// Changes of the plan as sent to the client; a change that loses data
/// (shortened retention included, F258) is a `delete`.
pub(super) fn describe(
    plan: &Plan,
    current: &ConfigDocument,
) -> Result<Vec<ConfigChange>, ValidationError> {
    let lines = plan.lines().iter().zip(plan.losses());
    plan.changes()
        .iter()
        .zip(lines)
        .map(|(change, (line, loses))| {
            let action = if *loses {
                ChangeAction::Delete
            } else {
                action_of(change, current)
            };
            Ok(ConfigChange {
                action,
                summary: ChangeSummary::new(line.as_str())?,
            })
        })
        .collect()
}

/// Kind of a change; a ban of a key already banned
/// changes its end.
fn action_of(change: &Change, current: &ConfigDocument) -> ChangeAction {
    match change {
        Change::CreateCategory { .. }
        | Change::CreateChannel { .. }
        | Change::AddAdmin(_)
        | Change::Role(RoleChange::Create { .. }) => ChangeAction::Create,
        Change::Ban(ban) => {
            let known = current
                .bans()
                .iter()
                .any(|b| b.public_key == ban.public_key);
            if known {
                ChangeAction::Modify
            } else {
                ChangeAction::Create
            }
        }
        Change::DeleteCategory { .. }
        | Change::DeleteChannel { .. }
        | Change::RemoveAdmin(_)
        | Change::Unban(_)
        | Change::Role(RoleChange::Delete { .. }) => ChangeAction::Delete,
        Change::SetNetwork(_) => ChangeAction::Restart,
        Change::RenameServer { .. }
        | Change::SetMaxUsers { .. }
        | Change::SetDefaults { .. }
        | Change::SetVideoLimits { .. }
        | Change::SetPriorityAttenuation { .. }
        | Change::SetStorageLimits { .. }
        | Change::SetGifLibrary { .. }
        | Change::SetProfileFeatures { .. }
        | Change::SetDirectFeatures { .. }
        | Change::SetDirectKeep { .. }
        | Change::SetServerPhoto { .. }
        | Change::SetLinkPreviews { .. }
        | Change::SetLinkPreviewDomains { .. }
        | Change::SetPlayback { .. }
        | Change::SetCompanionKey { .. }
        | Change::Role(
            RoleChange::Rename { .. } | RoleChange::Update { .. } | RoleChange::Move { .. },
        )
        | Change::UpdateCategory { .. }
        | Change::RenameCategory { .. }
        | Change::MoveCategory { .. }
        | Change::RenameChannel { .. }
        | Change::MoveChannel { .. }
        | Change::UpdateChannel { .. } => ChangeAction::Modify,
    }
}
