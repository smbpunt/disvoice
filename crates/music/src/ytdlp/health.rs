//! State of the program for the admin (F546), deduced from what happens to
//! the requests. No clock, no process.

use disvoice_protocol::RetryDelay;
use disvoice_protocol::companion::{CompanionFault, CompanionHealth, CompanionVersion};

use super::reason::Reason;

/// Requests in a row without an answer before `yt-dlp` counts as broken.
const BROKEN_AFTER: u32 = 3;

/// Time announced after a refusal of the address, in milliseconds. The program
/// does not hold its requests back yet: it says the shortest wait of F564.
const REFUSED_FOR_MS: u64 = 10 * 60 * 1000;

/// What `yt-dlp` was asked. They break apart: YouTube can refuse every sound
/// and still describe the videos, which happens before each sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    /// Description, search or playlist.
    Answer,
    /// Sound of a video.
    Sound,
}

/// What the last requests say of `yt-dlp`.
#[derive(Debug, Default)]
pub(super) struct Tracker {
    version: Option<CompanionVersion>,
    refused: bool,
    answers_broken: u32,
    sounds_broken: u32,
    update_failed: bool,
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

    /// This version now runs, but it was not seen to work: what was wrong with
    /// the previous one is still true.
    pub(super) fn installed_unproved(&mut self, version: CompanionVersion) {
        self.version = Some(version);
    }

    /// The last look for a new version succeeded, or not. Finding none is a
    /// success.
    pub(super) fn update_ended(&mut self, success: bool) {
        self.update_failed = !success;
    }

    /// Takes the end of a request into account. YouTube answering that a
    /// video is private or for adults means that everything works.
    pub(super) fn ended(&mut self, asked: Asked, failure: Option<Reason>) {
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
                self.answers_broken = 0;
                // A private video says nothing of the sounds.
                if asked == Asked::Sound && failure.is_none() {
                    self.sounds_broken = 0;
                }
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
            ) => {
                let broken = match asked {
                    Asked::Answer => &mut self.answers_broken,
                    Asked::Sound => &mut self.sounds_broken,
                };
                *broken = broken.saturating_add(1);
            }
        }
    }

    /// What to announce.
    pub(super) fn health(&self) -> CompanionHealth {
        let fault = if self.refused {
            Some(CompanionFault::YoutubeRefuses {
                retry_in_ms: refused_for(),
            })
        } else if self.answers_broken.max(self.sounds_broken) >= BROKEN_AFTER {
            Some(CompanionFault::ExtractorBroken)
        } else if self.update_failed {
            // The least of the three: everything still works.
            Some(CompanionFault::UpdateFailed)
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

fn refused_for() -> RetryDelay {
    RetryDelay::new(REFUSED_FOR_MS).expect("10 minutes, within the 30 of the type")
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
            tracker.ended(Asked::Answer, Some(Reason::NoSound));
        }
        assert_eq!(fault(&tracker), None);
        tracker.ended(Asked::Answer, Some(Reason::Unreachable));
        assert_eq!(fault(&tracker), Some(CompanionFault::ExtractorBroken));
        tracker.ended(Asked::Answer, Some(Reason::NotFound));
        assert_eq!(fault(&tracker), None);

        tracker.ended(Asked::Answer, Some(Reason::AddressRefused));
        let retry_in_ms = RetryDelay::new(600_000).unwrap();
        let refused = CompanionFault::YoutubeRefuses { retry_in_ms };
        assert_eq!(fault(&tracker), Some(refused));
        tracker.ended(Asked::Answer, None);
        assert_eq!(fault(&tracker), None);
    }

    /// F546: a description that works before each sound does not hide that no
    /// sound does.
    #[test]
    fn sounds_break_apart_from_the_answers() {
        let mut tracker = Tracker::default();
        tracker.installed(CompanionVersion::new("1").unwrap());
        for _ in 0..3 {
            assert_eq!(fault(&tracker), None);
            tracker.ended(Asked::Answer, None);
            tracker.ended(Asked::Sound, Some(Reason::LinkRefused));
        }
        for fine in [None, Some(Reason::NotFound)] {
            tracker.ended(Asked::Answer, fine);
            assert_eq!(fault(&tracker), Some(CompanionFault::ExtractorBroken));
        }
        tracker.ended(Asked::Sound, Some(Reason::NotFound));
        assert_eq!(fault(&tracker), Some(CompanionFault::ExtractorBroken));
        tracker.ended(Asked::Sound, None);
        assert_eq!(fault(&tracker), None);
    }

    /// F546, F550: a failed update is said, after anything worse, until one
    /// succeeds.
    #[test]
    fn a_failed_update_is_said_until_the_next_one() {
        let mut tracker = Tracker::default();
        tracker.update_ended(false);
        assert_eq!(fault(&tracker), Some(CompanionFault::ExtractorMissing));
        tracker.installed(CompanionVersion::new("1").unwrap());
        assert_eq!(fault(&tracker), None);
        tracker.update_ended(false);
        assert_eq!(fault(&tracker), Some(CompanionFault::UpdateFailed));
        for _ in 0..3 {
            tracker.ended(Asked::Answer, Some(Reason::Unknown));
        }
        assert_eq!(fault(&tracker), Some(CompanionFault::ExtractorBroken));
        tracker.ended(Asked::Answer, None);
        assert_eq!(fault(&tracker), Some(CompanionFault::UpdateFailed));
        tracker.update_ended(true);
        assert_eq!(fault(&tracker), None);
    }

    /// F550: a version that works no better hides nothing from the admin.
    #[test]
    fn an_unproved_version_keeps_what_was_wrong() {
        let mut tracker = Tracker::default();
        tracker.installed(CompanionVersion::new("1").unwrap());
        for _ in 0..3 {
            tracker.ended(Asked::Sound, Some(Reason::LinkRefused));
        }
        let version = CompanionVersion::new("2").unwrap();
        tracker.installed_unproved(version.clone());
        let broken = CompanionHealth::Degraded {
            yt_dlp: Some(version),
            reason: CompanionFault::ExtractorBroken,
        };
        assert_eq!(tracker.health(), broken);
    }

    #[test]
    fn a_new_version_starts_afresh() {
        let mut tracker = Tracker::default();
        tracker.installed(CompanionVersion::new("1").unwrap());
        for _ in 0..3 {
            tracker.ended(Asked::Answer, Some(Reason::Internal));
        }
        let version = CompanionVersion::new("2").unwrap();
        tracker.installed(version.clone());
        assert_eq!(tracker.health(), CompanionHealth::Ready { yt_dlp: version });
    }
}
