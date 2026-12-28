//! State announced to the server (F546): that of the extractor, and the room
//! left for the sounds.

use disvoice_protocol::companion::{CompanionFault, CompanionHealth};
use tokio::sync::watch;

/// Both states, as one.
pub(crate) struct HealthWatch {
    extractor: watch::Receiver<CompanionHealth>,
    full: watch::Receiver<bool>,
}

impl HealthWatch {
    pub(super) fn new(
        extractor: watch::Receiver<CompanionHealth>,
        full: watch::Receiver<bool>,
    ) -> Self {
        Self { extractor, full }
    }

    /// State to announce now.
    pub(crate) fn current(&mut self) -> CompanionHealth {
        let extractor = self.extractor.borrow_and_update().clone();
        let full = *self.full.borrow_and_update();
        combine(extractor, full)
    }

    /// Waits for a change; for ever if none can come any more.
    pub(crate) async fn changed(&mut self) {
        tokio::select! {
            Ok(()) = self.extractor.changed() => {}
            Ok(()) = self.full.changed() => {}
            else => std::future::pending().await,
        }
    }
}

/// Without room, nothing new is heard, nor installed: it is said before a
/// failed update. But a fault that also stops the searches matters more.
fn combine(extractor: CompanionHealth, full: bool) -> CompanionHealth {
    let full = |yt_dlp| {
        full.then_some(CompanionHealth::Degraded {
            yt_dlp,
            reason: CompanionFault::DiskFull,
        })
    };
    let said_first = match &extractor {
        CompanionHealth::Ready { yt_dlp } => full(Some(yt_dlp.clone())),
        CompanionHealth::Degraded { yt_dlp, reason } => match reason {
            CompanionFault::UpdateFailed => full(yt_dlp.clone()),
            CompanionFault::ExtractorMissing
            | CompanionFault::ExtractorBroken
            | CompanionFault::YoutubeRefuses { .. }
            | CompanionFault::DiskFull => None,
        },
    };
    said_first.unwrap_or(extractor)
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::RetryDelay;
    use disvoice_protocol::companion::CompanionVersion;

    use super::*;

    #[test]
    fn a_full_disk_is_said_when_nothing_worse_is() {
        let version = CompanionVersion::new("1").unwrap();
        let ready = CompanionHealth::Ready {
            yt_dlp: version.clone(),
        };
        let degraded = |reason| CompanionHealth::Degraded {
            yt_dlp: Some(version.clone()),
            reason,
        };
        assert_eq!(combine(ready.clone(), false), ready);
        assert_eq!(combine(ready, true), degraded(CompanionFault::DiskFull));
        let failed = degraded(CompanionFault::UpdateFailed);
        assert_eq!(combine(failed.clone(), false), failed);
        assert_eq!(combine(failed, true), degraded(CompanionFault::DiskFull));
        let refused = degraded(CompanionFault::YoutubeRefuses {
            retry_in_ms: RetryDelay::new(1).unwrap(),
        });
        assert_eq!(combine(refused.clone(), true), refused);
    }
}
