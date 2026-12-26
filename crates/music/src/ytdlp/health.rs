//! State of the program for the admin (F546), deduced from what happens to
//! the requests. No clock, no process.

use disvoice_protocol::companion::{CompanionFault, CompanionHealth, CompanionVersion};

use super::reason::Reason;

/// Requests in a row without an answer before `yt-dlp` counts as broken.
const BROKEN_AFTER: u32 = 3;

/// What the last requests say of `yt-dlp`.
#[derive(Debug, Default)]
pub(super) struct Tracker {
    version: Option<CompanionVersion>,
    refused: bool,
    broken_in_a_row: u32,
}

impl Tracker {
    /// This version is now the one that runs; what was known of the previous
    /// one is forgotten.
    pub(super) fn installed(&mut self, version: CompanionVersion) {
        *self = Self {
            version: Some(version),
            ..Self::default()
        };
    }

    /// Takes the end of a request into account. YouTube answering that a
    /// video is private or for adults means that everything works.
    pub(super) fn ended(&mut self, failure: Option<Reason>) {
        match failure {
            None
            | Some(
                Reason::NotFound
                | Reason::NotPlayable
                | Reason::Live
                | Reason::AdultsOnly
                | Reason::TooLong,
            ) => {
                self.refused = false;
                self.broken_in_a_row = 0;
            }
            Some(Reason::AddressRefused) => self.refused = true,
            Some(
                // One video in a hundred has no sound; three in a row, and it
                // is `yt-dlp` that does not see them any more.
                Reason::NoSound
                | Reason::LinkRefused
                | Reason::Unreachable
                | Reason::Unknown
                | Reason::Internal,
            ) => self.broken_in_a_row = self.broken_in_a_row.saturating_add(1),
        }
    }

    /// What to announce.
    pub(super) fn health(&self) -> CompanionHealth {
        let fault = if self.refused {
            Some(CompanionFault::YoutubeRefuses)
        } else if self.broken_in_a_row >= BROKEN_AFTER {
            Some(CompanionFault::ExtractorBroken)
        } else {
            None
        };
        match (self.version.clone(), fault) {
            (None, _) => CompanionHealth::Degraded {
                yt_dlp: None,
                reason: CompanionFault::ExtractorMissing,
            },
            (Some(yt_dlp), None) => CompanionHealth::Ready { yt_dlp },
            (yt_dlp, Some(reason)) => CompanionHealth::Degraded { yt_dlp, reason },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fault(tracker: &Tracker) -> Option<CompanionFault> {
        match tracker.health() {
            CompanionHealth::Ready { .. } => None,
            CompanionHealth::Degraded { reason, .. } => Some(reason),
        }
    }

    /// F546: what is wrong is said, and forgotten once it works again.
    #[test]
    fn faults_come_and_go() {
        let mut tracker = Tracker::default();
        assert_eq!(fault(&tracker), Some(CompanionFault::ExtractorMissing));
        tracker.installed(CompanionVersion::new("2026.12.22").unwrap());
        assert_eq!(fault(&tracker), None);

        for _ in 0..2 {
            tracker.ended(Some(Reason::NoSound));
        }
        assert_eq!(fault(&tracker), None);
        tracker.ended(Some(Reason::Unreachable));
        assert_eq!(fault(&tracker), Some(CompanionFault::ExtractorBroken));
        tracker.ended(Some(Reason::NotFound));
        assert_eq!(fault(&tracker), None);

        tracker.ended(Some(Reason::AddressRefused));
        assert_eq!(fault(&tracker), Some(CompanionFault::YoutubeRefuses));
        tracker.ended(None);
        assert_eq!(fault(&tracker), None);
    }

    #[test]
    fn a_new_version_starts_afresh() {
        let mut tracker = Tracker::default();
        tracker.installed(CompanionVersion::new("1").unwrap());
        for _ in 0..3 {
            tracker.ended(Some(Reason::Internal));
        }
        let version = CompanionVersion::new("2").unwrap();
        tracker.installed(version.clone());
        assert_eq!(tracker.health(), CompanionHealth::Ready { yt_dlp: version });
    }
}
