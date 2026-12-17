//! The total quota set by the environment of the server (F271): neither
//! the configuration requests nor the mirror file change it.

use super::ProvisioningError;
use crate::config::{Change, TOTAL_QUOTA_VARIABLE};
use crate::files::TotalQuota;

/// Refuses `changes` if one of them changes the total quota set by the
/// environment (F271): the file and `apply_config` cannot change it.
pub(crate) fn check_total_quota(
    changes: &[Change],
    total_quota: TotalQuota,
) -> Result<(), ProvisioningError> {
    for change in changes {
        if let Change::SetStorageLimits { to, .. } = change {
            total_quota
                .allows(to.total_quota_bytes)
                .map_err(|_| ProvisioningError::Invalid {
                    line: None,
                    message: format!(
                        "total_quota_mb est fixé par la variable d'environnement \
                         {TOTAL_QUOTA_VARIABLE} du serveur : il ne se change ni par le \
                         fichier ni par le protocole"
                    ),
                })?;
        }
    }
    Ok(())
}
