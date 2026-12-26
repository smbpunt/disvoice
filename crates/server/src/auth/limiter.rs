//! Limit of failed login attempts per IP address.
//!
//! Sliding window: an address that accumulates `max_failures` failures over the
//! window duration is refused until the oldest one leaves the
//! window. Pure type: the time is passed as a parameter.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;

use disvoice_protocol::Timestamp;

/// Number of tracked addresses beyond which expired entries are purged.
const PRUNE_THRESHOLD: usize = 4096;

/// Settings of the limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LimiterPolicy {
    /// Failures tolerated in the window.
    pub(crate) max_failures: usize,
    /// Window duration, in milliseconds.
    pub(crate) window_millis: i64,
}

impl LimiterPolicy {
    /// Server setting: 5 failures per minute.
    pub(crate) const DEFAULT: LimiterPolicy = LimiterPolicy {
        max_failures: 5,
        window_millis: 60_000,
    };

    /// Attempts of the music program, successes included: 10 per minute. It
    /// makes 7 at most when it looks for a lost server.
    pub(crate) const MUSIC: LimiterPolicy = LimiterPolicy {
        max_failures: 10,
        window_millis: 60_000,
    };
}

/// Blocked address: delay before being able to retry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Blocked {
    /// Remaining seconds (rounded up, at least 1).
    pub(crate) retry_after_secs: u64,
}

/// Failure counter per IP address.
#[derive(Debug)]
pub(crate) struct AttemptLimiter {
    policy: LimiterPolicy,
    failures: HashMap<IpAddr, VecDeque<Timestamp>>,
}

impl AttemptLimiter {
    /// Empty limiter.
    pub(crate) fn new(policy: LimiterPolicy) -> Self {
        Self {
            policy,
            failures: HashMap::new(),
        }
    }

    /// Can this address attempt a connection at `now`?
    pub(crate) fn check(&mut self, ip: IpAddr, now: Timestamp) -> Result<(), Blocked> {
        let policy = self.policy;
        let Some(times) = self.failures.get_mut(&ip) else {
            return Ok(());
        };
        drop_expired(times, now, policy.window_millis);
        if times.is_empty() {
            self.failures.remove(&ip);
            return Ok(());
        }
        if times.len() < policy.max_failures {
            return Ok(());
        }
        let oldest = times.front().copied().unwrap_or(now);
        let remaining_millis = (oldest.0 + policy.window_millis - now.0).max(1);
        let retry_after_secs = u64::try_from((remaining_millis + 999) / 1000).unwrap_or(1);
        Err(Blocked { retry_after_secs })
    }

    /// Opens an attempt: refused if the address is blocked, otherwise counted
    /// in advance as a failure. This way, attempts launched in parallel never
    /// exceed the limit. A successful attempt is then
    /// forgiven with `forgive`.
    pub(crate) fn begin(&mut self, ip: IpAddr, now: Timestamp) -> Result<(), Blocked> {
        self.check(ip, now)?;
        self.record_failure(ip, now);
        Ok(())
    }

    /// Cancels the last attempt counted for this address (success, or
    /// refusal that is not an intrusion attempt).
    pub(crate) fn forgive(&mut self, ip: IpAddr) {
        if let Some(times) = self.failures.get_mut(&ip) {
            times.pop_back();
            if times.is_empty() {
                self.failures.remove(&ip);
            }
        }
    }

    /// Records a login failure from this address.
    pub(crate) fn record_failure(&mut self, ip: IpAddr, now: Timestamp) {
        if self.failures.len() >= PRUNE_THRESHOLD {
            self.prune(now);
        }
        let times = self.failures.entry(ip).or_default();
        drop_expired(times, now, self.policy.window_millis);
        times.push_back(now);
        // No need to keep more failures than the threshold.
        while times.len() > self.policy.max_failures {
            times.pop_front();
        }
    }

    fn prune(&mut self, now: Timestamp) {
        let window = self.policy.window_millis;
        self.failures.retain(|_, times| {
            drop_expired(times, now, window);
            !times.is_empty()
        });
    }
}

fn drop_expired(times: &mut VecDeque<Timestamp>, now: Timestamp, window_millis: i64) {
    while times
        .front()
        .is_some_and(|time| now.0 - time.0 >= window_millis)
    {
        times.pop_front();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: LimiterPolicy = LimiterPolicy {
        max_failures: 3,
        window_millis: 10_000,
    };

    fn ip(last: u8) -> IpAddr {
        IpAddr::from([192, 0, 2, last])
    }

    #[test]
    fn blocks_after_max_failures_then_recovers() {
        let mut limiter = AttemptLimiter::new(POLICY);
        for second in 0..3 {
            assert!(limiter.check(ip(1), Timestamp(second * 1000)).is_ok());
            limiter.record_failure(ip(1), Timestamp(second * 1000));
        }
        let blocked = limiter.check(ip(1), Timestamp(3_000)).unwrap_err();
        assert_eq!(blocked.retry_after_secs, 7);
        // Another address is not affected.
        assert!(limiter.check(ip(2), Timestamp(3_000)).is_ok());
        // The first failure leaves the window at 10 s.
        assert!(limiter.check(ip(1), Timestamp(9_999)).is_err());
        assert!(limiter.check(ip(1), Timestamp(10_000)).is_ok());
    }

    #[test]
    fn old_failures_do_not_count() {
        let mut limiter = AttemptLimiter::new(POLICY);
        limiter.record_failure(ip(1), Timestamp(0));
        limiter.record_failure(ip(1), Timestamp(1_000));
        limiter.record_failure(ip(1), Timestamp(20_000));
        assert!(limiter.check(ip(1), Timestamp(20_001)).is_ok());
    }

    #[test]
    fn parallel_attempts_cannot_exceed_the_limit() {
        let mut limiter = AttemptLimiter::new(POLICY);
        for _ in 0..3 {
            assert!(limiter.begin(ip(1), Timestamp(0)).is_ok());
        }
        assert!(limiter.begin(ip(1), Timestamp(0)).is_err());
        limiter.forgive(ip(1));
        assert!(limiter.begin(ip(1), Timestamp(0)).is_ok());
    }

    #[test]
    fn forgiven_attempts_do_not_count() {
        let mut limiter = AttemptLimiter::new(POLICY);
        for _ in 0..10 {
            limiter.begin(ip(1), Timestamp(0)).unwrap();
            limiter.forgive(ip(1));
        }
        assert!(limiter.failures.is_empty());
    }

    #[test]
    fn prune_forgets_expired_addresses() {
        let mut limiter = AttemptLimiter::new(POLICY);
        limiter.record_failure(ip(1), Timestamp(0));
        limiter.prune(Timestamp(60_000));
        assert!(limiter.failures.is_empty());
    }
}
