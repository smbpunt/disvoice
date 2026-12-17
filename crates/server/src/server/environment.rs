//! What the environment of the server imposes at startup: the total quota
//! (`DISVOICE_TOTAL_QUOTA_MB`, F271), written in the settings over the file
//! and the database.

use disvoice_protocol::QuotaBytes;

use super::StartError;
use crate::administration::LimitsWriter;
use crate::config::TOTAL_QUOTA_VARIABLE;
use crate::files::TotalQuota;
use crate::mirror::MirrorLink;
use crate::server_info::SettingsStore;
use crate::storage::{Database, StoreError};

/// Total quota after startup, and whether the settings changed for it.
#[derive(Debug, Clone, Copy)]
pub(super) struct ImposedQuota {
    /// Who sets the total quota from now on.
    pub(super) total: TotalQuota,
    changed: bool,
}

impl ImposedQuota {
    /// The mirror file is rewritten with the imposed quota.
    pub(super) fn notify(self, link: &MirrorLink) {
        if self.changed {
            link.notify();
        }
    }
}

/// Writes the total quota of the environment in the settings, if it sets
/// one.
pub(super) async fn impose_total_quota(
    database: &Database,
    imposed: Option<QuotaBytes>,
) -> Result<ImposedQuota, StartError> {
    let total = imposed.map_or(TotalQuota::Settings, TotalQuota::Environment);
    let changed = database
        .call(move |store| {
            let Some(limits) = total.imposed(store.server_settings()?.limits) else {
                return Ok::<_, StoreError>(false);
            };
            store.set_storage_limits(limits)?;
            Ok(true)
        })
        .await??;
    if let TotalQuota::Environment(value) = total {
        tracing::info!(
            "total quota set by {TOTAL_QUOTA_VARIABLE}: {} bytes",
            value.get()
        );
    }
    Ok(ImposedQuota { total, changed })
}
