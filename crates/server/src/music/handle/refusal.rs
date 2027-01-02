//! YouTube refuses the address of the program (F564): how long, for the voice
//! task and for whoever asks for something meanwhile. The program holds the
//! wait, and says what is left of it.

use std::time::Duration;

use disvoice_protocol::RetryDelay;
use disvoice_protocol::companion::{CompanionFailure, CompanionFault, CompanionHealth};

use super::{Music, Place, Serial};
use crate::music::sound::{SoundEvent, wait_left};

/// Two ends of a refusal closer than this are the same one: the program tells
/// what is left of it, which takes some time to come.
const SAME_REFUSAL: Duration = Duration::from_secs(1);

impl Music {
    /// What is left of the refusal of YouTube, during which the program finds
    /// nothing (F564); `None`: there is none.
    pub(crate) fn refusal(&self) -> Option<RetryDelay> {
        let (until, now) = (self.place.borrow().refused_until, self.timer.elapsed());
        let until = until.filter(|until| *until > now)?;
        Some(wait_left(until, now))
    }

    /// The program of this connection could not do something, for this reason:
    /// a refusal of its address holds for everything it is asked (F564), and
    /// can be told there before its health says so.
    pub(in crate::music) fn failed(&self, serial: Serial, reason: CompanionFailure) {
        let CompanionFailure::AddressRefused { retry_in_ms } = reason else {
            return;
        };
        self.place.send_if_modified(|place| {
            if place.holds(serial) {
                self.refuse(place, Some(self.after(retry_in_ms)));
            }
            // Nobody waits for it there.
            false
        });
    }

    /// Notes what this new health says of the refusal of YouTube. Without
    /// `yt-dlp`, the program does not say whether it is over.
    pub(super) fn heed(&self, place: &mut Place, health: &CompanionHealth) {
        let missing = CompanionFault::ExtractorMissing;
        if !matches!(health, CompanionHealth::Degraded { reason, .. } if *reason == missing) {
            self.refuse(place, self.refusal_in(health));
        }
    }

    /// End of the refusal of YouTube that this health tells, if it does.
    pub(super) fn refusal_in(&self, health: &CompanionHealth) -> Option<Duration> {
        let CompanionHealth::Degraded { reason, .. } = health else {
            return None;
        };
        match reason {
            CompanionFault::YoutubeRefuses { retry_in_ms } => Some(self.after(*retry_in_ms)),
            CompanionFault::ExtractorMissing
            | CompanionFault::ExtractorBroken
            | CompanionFault::UpdateFailed
            | CompanionFault::DiskFull
            | CompanionFault::Unknown => None,
        }
    }

    fn after(&self, delay: RetryDelay) -> Duration {
        self.timer.elapsed() + Duration::from_millis(delay.get())
    }

    /// Notes until when YouTube refuses the address of the program, or that it
    /// no longer does. The same refusal, told again a little later, is no news.
    fn refuse(&self, place: &mut Place, until: Option<Duration>) {
        let now = self.timer.elapsed();
        let known = match (place.refused_until, until) {
            (Some(known), Some(until)) => known > now && known.abs_diff(until) < SAME_REFUSAL,
            (known, until) => known == until,
        };
        if !known {
            place.refused_until = until;
            self.tell_voice(SoundEvent::Refused { until });
        }
    }
}
