//! Changements d'un plan tels qu'envoyés au client : nature et phrase.

use disvoice_protocol::{ChangeAction, ChangeSummary, ConfigChange, ValidationError};

use crate::config::{Change, ConfigDocument, Plan};

/// Changements du plan tels qu'envoyés au client.
pub(super) fn describe(
    plan: &Plan,
    current: &ConfigDocument,
) -> Result<Vec<ConfigChange>, ValidationError> {
    plan.changes()
        .iter()
        .zip(plan.lines())
        .map(|(change, line)| {
            Ok(ConfigChange {
                action: action_of(change, current),
                summary: ChangeSummary::new(line.as_str())?,
            })
        })
        .collect()
}

/// Nature d'un changement ; un bannissement d'une clé déjà bannie en
/// change la fin.
fn action_of(change: &Change, current: &ConfigDocument) -> ChangeAction {
    match change {
        Change::CreateCategory { .. } | Change::CreateChannel { .. } | Change::AddAdmin(_) => {
            ChangeAction::Create
        }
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
        | Change::Unban(_) => ChangeAction::Delete,
        Change::SetNetwork(_) => ChangeAction::Restart,
        Change::RenameServer { .. }
        | Change::SetMaxUsers { .. }
        | Change::SetDefaultBitrate { .. }
        | Change::SetShareMaxBitrate { .. }
        | Change::RenameCategory { .. }
        | Change::MoveCategory { .. }
        | Change::RenameChannel { .. }
        | Change::MoveChannel { .. }
        | Change::UpdateChannel { .. } => ChangeAction::Modify,
    }
}
