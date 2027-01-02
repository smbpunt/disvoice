//! When to look for a new version: every day, and sooner when something is
//! wrong, less and less often.

use std::time::Duration;

use disvoice_protocol::companion::{CompanionFault, CompanionHealth};
use tokio::sync::watch;
use tokio::time::sleep;

/// Delays between two looks.
#[derive(Debug, Clone, Copy)]
pub struct UpdateDelays {
    /// When everything works.
    pub usual: Duration,
    /// Shortest one when `yt-dlp` no longer works or could not be updated;
    /// doubled each time, up to the usual one. Never shorter than the
    /// download of a sound: the files of a version are removed two updates
    /// later, when nothing can use them any more.
    pub broken: Duration,
    /// The same when there is no `yt-dlp` at all.
    pub missing: Duration,
}

impl Default for UpdateDelays {
    fn default() -> Self {
        Self {
            usual: Duration::from_secs(24 * 3600),
            broken: Duration::from_secs(3600),
            missing: Duration::from_secs(60),
        }
    }
}

/// How a look for a new version left things.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Left {
    /// With a `yt-dlp`, and nothing more to do, whether it succeeded or not.
    Done,
    /// Without any `yt-dlp`.
    Missing,
    /// With a new version still to try, because YouTube refuses this machine
    /// (F564). It is tried later like a broken one is: less and less often,
    /// for its trial can be what YouTube refuses.
    PutOff,
}

/// Looks in a row that did not make it work.
#[derive(Debug, Default)]
pub(super) struct Rhythm {
    vain: u32,
    /// Was there no `yt-dlp` at the last one?
    missing: bool,
}

impl Rhythm {
    /// Waits for the next look, after this one.
    pub(super) async fn wait(
        &mut self,
        delays: &UpdateDelays,
        left: Left,
        mut health: watch::Receiver<CompanionHealth>,
    ) {
        let put_off = left == Left::PutOff;
        let still_wrong = put_off || calls_for_an_update(&health.borrow());
        let least = self.least(delays, left == Left::Missing, still_wrong);
        let wrong = async {
            sleep(least).await;
            if put_off {
                return;
            }
            if health.wait_for(calls_for_an_update).await.is_err() {
                // No `yt-dlp` any more: the usual delay is enough.
                std::future::pending().await
            }
        };
        tokio::select! {
            () = wrong => {}
            () = sleep(delays.usual) => {}
        }
    }

    /// Shortest wait before the next look.
    fn least(&mut self, delays: &UpdateDelays, missing: bool, still_wrong: bool) -> Duration {
        if !still_wrong || missing != self.missing {
            self.vain = 0;
        }
        self.missing = missing;
        let first = if missing {
            delays.missing
        } else {
            delays.broken
        };
        let wait = first.saturating_mul(2_u32.saturating_pow(self.vain));
        if still_wrong {
            self.vain = self.vain.saturating_add(1);
        }
        wait.min(delays.usual)
    }
}

/// Could a new version make it work again?
fn calls_for_an_update(health: &CompanionHealth) -> bool {
    match health {
        CompanionHealth::Ready { .. } => false,
        CompanionHealth::Degraded { reason, .. } => match reason {
            CompanionFault::ExtractorMissing
            | CompanionFault::ExtractorBroken
            | CompanionFault::UpdateFailed => true,
            CompanionFault::YoutubeRefuses { .. }
            | CompanionFault::DiskFull
            | CompanionFault::Unknown => false,
        },
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::RetryDelay;
    use disvoice_protocol::companion::CompanionVersion;

    use super::*;

    /// F550: what a new version does not repair is not tried in a fast loop.
    #[test]
    fn vain_looks_are_further_and_further_apart() {
        let delays = UpdateDelays::default();
        let mut rhythm = Rhythm::default();
        let mut hours = |still_wrong| {
            let wait = rhythm.least(&delays, false, still_wrong);
            wait.as_secs() / 3600
        };
        let vain: Vec<_> = (0..7).map(|_| hours(true)).collect();
        assert_eq!(vain, [1, 2, 4, 8, 16, 24, 24]);
        assert_eq!([hours(false), hours(true), hours(true)], [1, 1, 2]);

        let mut minutes = |missing| rhythm.least(&delays, missing, true).as_secs() / 60;
        let missing: Vec<_> = (0..12).map(|_| minutes(true)).collect();
        let expected = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 1440];
        assert_eq!(missing, expected);
        // Found, but broken: nothing was tried for that yet.
        assert_eq!([minutes(false), minutes(false)], [60, 120]);
    }

    fn state(reason: Option<CompanionFault>) -> CompanionHealth {
        let version = CompanionVersion::new("1").unwrap();
        match reason {
            None => CompanionHealth::Ready { yt_dlp: version },
            Some(reason) => CompanionHealth::Degraded {
                yt_dlp: Some(version),
                reason,
            },
        }
    }

    /// F550: every day, or as soon as `yt-dlp` breaks, but not right after a
    /// look.
    #[tokio::test(start_paused = true)]
    async fn a_broken_version_does_not_wait_for_the_next_day() {
        let delays = UpdateDelays::default();
        let retry_in_ms = RetryDelay::new(1).unwrap();
        let hours = |from: tokio::time::Instant| from.elapsed().as_secs() / 3600;
        for (reason, expected) in [
            (None, 24),
            (Some(CompanionFault::YoutubeRefuses { retry_in_ms }), 24),
            (Some(CompanionFault::DiskFull), 24),
            (Some(CompanionFault::ExtractorBroken), 1),
            (Some(CompanionFault::UpdateFailed), 1),
        ] {
            let (_health, seen) = watch::channel(state(reason));
            let from = tokio::time::Instant::now();
            Rhythm::default().wait(&delays, Left::Done, seen).await;
            assert_eq!(hours(from), expected, "{reason:?}");
        }

        let (health, seen) = watch::channel(state(None));
        let from = tokio::time::Instant::now();
        let breaks = async {
            sleep(Duration::from_secs(5 * 3600)).await;
            health.send_replace(state(Some(CompanionFault::ExtractorBroken)));
        };
        let mut rhythm = Rhythm::default();
        tokio::join!(rhythm.wait(&delays, Left::Done, seen), breaks);
        assert_eq!(hours(from), 5);
    }
    /// F564: a version put off is tried an hour later, not the next day, and
    /// less and less often if YouTube still refuses.
    #[tokio::test(start_paused = true)]
    async fn a_version_put_off_does_not_wait_for_the_next_day() {
        let delays = UpdateDelays::default();
        let mut rhythm = Rhythm::default();
        let mut hours = Vec::new();
        for left in [Left::PutOff, Left::PutOff, Left::Done, Left::PutOff] {
            let (_health, seen) = watch::channel(state(None));
            let from = tokio::time::Instant::now();
            rhythm.wait(&delays, left, seen).await;
            hours.push(from.elapsed().as_secs() / 3600);
        }
        assert_eq!(hours, [1, 2, 24, 1]);
    }
}
