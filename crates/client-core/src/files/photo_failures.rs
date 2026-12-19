//! Profile pictures that could not be fetched (F300): a lasting failure
//! (`404`, a header or a type refused) keeps its member in initials until
//! the next session of its server; a passing one (`503`, the network) is
//! tried again at most [`MAX_RETRIES`] times, [`RETRY_AFTER`] apart.

use std::time::{Duration, Instant};

use disvoice_protocol::AvatarId;

use crate::servers::ServerId;

/// Tries again after a passing failure, at most.
pub(crate) const MAX_RETRIES: u8 = 2;
/// Wait before trying a picture again.
pub(crate) const RETRY_AFTER: Duration = Duration::from_secs(30);

/// How a fetch failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FetchFailure {
    /// Not a picture to show, or gone: not before the next session.
    Lasting,
    /// The server was busy, or the network failed: tried again later.
    Passing,
}

#[derive(Debug, Clone, Copy)]
enum Failure {
    Lasting,
    Passing { failures: u8, again: Instant },
}

/// Failures, by server and picture, until the server's next session;
/// few, read in a list.
#[derive(Debug, Clone, Default)]
pub(crate) struct Failures {
    failed: Vec<((ServerId, AvatarId), Failure)>,
    /// Last moment a retry was found due.
    checked: Option<Instant>,
}

impl Failures {
    fn find(&self, server: ServerId, avatar: &AvatarId) -> Option<&Failure> {
        self.failed
            .iter()
            .find(|((at, failed), _)| *at == server && failed == avatar)
            .map(|(_, failure)| failure)
    }

    /// The fetch of `avatar` failed `now`.
    pub(crate) fn add(
        &mut self,
        (server, avatar): (ServerId, &AvatarId),
        failure: FetchFailure,
        now: Instant,
    ) {
        let before = match self.find(server, avatar) {
            Some(Failure::Passing { failures, .. }) => *failures,
            Some(Failure::Lasting) | None => 0,
        };
        let failed = match failure {
            FetchFailure::Lasting => Failure::Lasting,
            FetchFailure::Passing if before >= MAX_RETRIES => Failure::Lasting,
            FetchFailure::Passing => Failure::Passing {
                failures: before + 1,
                again: now + RETRY_AFTER,
            },
        };
        self.forget(server, avatar);
        self.failed.push(((server, avatar.clone()), failed));
    }

    /// The picture arrived: its passing failures are forgotten.
    pub(crate) fn forget(&mut self, server: ServerId, avatar: &AvatarId) {
        self.failed
            .retain(|((at, failed), _)| *at != server || failed != avatar);
    }

    /// The passing failures of the pictures no longer wanted are
    /// forgotten: nothing waits to be tried again for them.
    pub(crate) fn keep_wanted(&mut self, wanted: impl Fn(ServerId, &AvatarId) -> bool) {
        self.failed
            .retain(|((server, avatar), failure)| match failure {
                Failure::Lasting => true,
                Failure::Passing { .. } => wanted(*server, avatar),
            });
    }

    /// May `avatar` be fetched `now`?
    pub(crate) fn allows(&self, server: ServerId, avatar: &AvatarId, now: Instant) -> bool {
        match self.find(server, avatar) {
            None => true,
            Some(Failure::Lasting) => false,
            Some(Failure::Passing { again, .. }) => now >= *again,
        }
    }

    /// Has a picture become due again since the last call?
    pub(crate) fn due(&mut self, now: Instant) -> bool {
        let since = self.checked.replace(now);
        self.failed.iter().any(|(_, failure)| match failure {
            Failure::Lasting => false,
            Failure::Passing { again, .. } => {
                *again <= now && since.is_none_or(|since| *again > since)
            }
        })
    }

    /// Is a picture waiting to be tried again?
    pub(crate) fn waiting(&self) -> bool {
        self.failed
            .iter()
            .any(|(_, failure)| matches!(failure, Failure::Passing { .. }))
    }

    /// The failures of the servers for which `keep` is false are forgotten.
    pub(crate) fn retain(&mut self, keep: impl Fn(ServerId) -> bool) {
        self.failed.retain(|((server, _), _)| keep(*server));
    }

    pub(crate) fn clear(&mut self) {
        self.failed.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn avatar() -> AvatarId {
        AvatarId::new("a").unwrap_or_else(|error| panic!("{error}"))
    }

    #[test]
    fn a_passing_failure_is_tried_twice_more_then_waits_for_the_session() {
        let (mut failures, start, server) = (Failures::default(), Instant::now(), ServerId(1));
        let picture = avatar();
        failures.add((server, &picture), FetchFailure::Passing, start);
        assert!(!failures.allows(server, &picture, start + Duration::from_secs(29)));
        let later = start + RETRY_AFTER;
        assert!(failures.allows(server, &picture, later));
        assert!(failures.due(later) && !failures.due(later));
        failures.add((server, &picture), FetchFailure::Passing, later);
        let last = later + RETRY_AFTER;
        assert!(failures.allows(server, &picture, last));
        failures.add((server, &picture), FetchFailure::Passing, last);
        assert!(!failures.allows(server, &picture, last + RETRY_AFTER * 10));
        assert!(!failures.waiting());
        failures.retain(|_| false);
        assert!(failures.allows(server, &picture, last));
        failures.add((server, &picture), FetchFailure::Passing, last);
        failures.forget(server, &picture);
        assert!(!failures.waiting(), "arrived: nothing waits");
        failures.add((server, &picture), FetchFailure::Passing, last);
        failures.keep_wanted(|_, _| false);
        assert!(!failures.waiting(), "no longer wanted: nothing waits");
        assert!(failures.allows(server, &picture, last));
    }

    #[test]
    fn a_lasting_failure_waits_for_the_session() {
        let (mut failures, now) = (Failures::default(), Instant::now());
        failures.add((ServerId(1), &avatar()), FetchFailure::Lasting, now);
        assert!(!failures.allows(ServerId(1), &avatar(), now + RETRY_AFTER * 10));
        assert!(failures.allows(ServerId(2), &avatar(), now));
    }
}
