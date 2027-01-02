//! State announced to the server (F546): that of the extractor, the refusals
//! of YouTube (F564), and the room left for the sounds.

use disvoice_protocol::RetryDelay;
use disvoice_protocol::companion::{CompanionFault, CompanionHealth};
use tokio::sync::watch;

use crate::ytdlp::RefusalWatch;

/// These states, as one.
pub(crate) struct HealthWatch {
    extractor: watch::Receiver<CompanionHealth>,
    refusal: RefusalWatch,
    full: watch::Receiver<bool>,
}

impl HealthWatch {
    pub(super) fn new(
        extractor: watch::Receiver<CompanionHealth>,
        refusal: RefusalWatch,
        full: watch::Receiver<bool>,
    ) -> Self {
        Self {
            extractor,
            refusal,
            full,
        }
    }

    /// State to announce now, with what is left of a wait.
    pub(crate) fn current(&mut self) -> CompanionHealth {
        let extractor = self.extractor.borrow_and_update().clone();
        let full = *self.full.borrow_and_update();
        combine(extractor, self.refusal.left(), full)
    }

    /// Waits for a change; for ever if none can come any more.
    pub(crate) async fn changed(&mut self) {
        tokio::select! {
            Ok(()) = self.extractor.changed() => {}
            Ok(()) = self.full.changed() => {}
            // The beginning or the end of a wait.
            () = self.refusal.changed() => {}
        }
    }
}

/// The worst comes first: no `yt-dlp`, then a refusal, during which the rest
/// does not matter. Without room, nothing new is heard, nor installed: it is
/// said before a failed update, but after a fault that also stops the
/// searches.
fn combine(extractor: CompanionHealth, refused: Option<RetryDelay>, full: bool) -> CompanionHealth {
    let (yt_dlp, own) = match extractor {
        CompanionHealth::Ready { yt_dlp } => (Some(yt_dlp), None),
        CompanionHealth::Degraded { yt_dlp, reason } => (yt_dlp, Some(reason)),
    };
    let refused = refused.map(|retry_in_ms| CompanionFault::YoutubeRefuses { retry_in_ms });
    let full = full.then_some(CompanionFault::DiskFull);
    let worst = match own {
        Some(CompanionFault::ExtractorMissing) => own,
        Some(
            CompanionFault::ExtractorBroken
            | CompanionFault::YoutubeRefuses { .. }
            | CompanionFault::DiskFull
            | CompanionFault::Unknown,
        ) => refused.or(own),
        Some(CompanionFault::UpdateFailed) | None => refused.or(full).or(own),
    };
    match (yt_dlp, worst) {
        (Some(yt_dlp), None) => CompanionHealth::Ready { yt_dlp },
        (yt_dlp, worst) => CompanionHealth::Degraded {
            yt_dlp,
            reason: worst.unwrap_or(CompanionFault::ExtractorMissing),
        },
    }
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
        assert_eq!(combine(ready.clone(), None, false), ready);
        let full = degraded(CompanionFault::DiskFull);
        assert_eq!(combine(ready.clone(), None, true), full);
        let failed = degraded(CompanionFault::UpdateFailed);
        assert_eq!(combine(failed.clone(), None, false), failed);
        assert_eq!(combine(failed.clone(), None, true), full);
        let broken = degraded(CompanionFault::ExtractorBroken);
        assert_eq!(combine(broken.clone(), None, true), broken);

        // F564: said before everything but a missing `yt-dlp`.
        let retry_in_ms = RetryDelay::new(1).unwrap();
        let refused = degraded(CompanionFault::YoutubeRefuses { retry_in_ms });
        for extractor in [ready, failed, broken, refused.clone()] {
            for full in [false, true] {
                let said = combine(extractor.clone(), Some(retry_in_ms), full);
                assert_eq!(said, refused);
            }
        }
        let missing = CompanionHealth::Degraded {
            yt_dlp: None,
            reason: CompanionFault::ExtractorMissing,
        };
        assert_eq!(combine(missing.clone(), Some(retry_in_ms), true), missing);
    }
}
