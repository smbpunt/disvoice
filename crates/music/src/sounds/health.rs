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

/// Without room, nothing new is heard; but a fault of the extractor, which
/// also stops the searches, matters more.
fn combine(extractor: CompanionHealth, full: bool) -> CompanionHealth {
    match extractor {
        CompanionHealth::Ready { yt_dlp } if full => CompanionHealth::Degraded {
            yt_dlp: Some(yt_dlp),
            reason: CompanionFault::DiskFull,
        },
        CompanionHealth::Ready { .. } | CompanionHealth::Degraded { .. } => extractor,
    }
}

#[cfg(test)]
mod tests {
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
        let refused = degraded(CompanionFault::YoutubeRefuses);
        assert_eq!(combine(refused.clone(), true), refused);
    }
}
