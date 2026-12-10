//! Limit on provider requests per minute (F98), over a sliding window.
//! Pure logic: the time is passed as a parameter.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::config::RequestsPerMinute;

/// Window of the limit.
const WINDOW: Duration = Duration::from_secs(60);

/// Requests made in the last minute.
#[derive(Debug)]
pub struct RequestLimiter {
    limit: RequestsPerMinute,
    recent: VecDeque<Instant>,
}

impl RequestLimiter {
    /// Empty limiter.
    pub fn new(limit: RequestsPerMinute) -> Self {
        Self {
            limit,
            recent: VecDeque::new(),
        }
    }

    /// Counts a request at `now` if the limit allows it; otherwise returns
    /// the wait before the next possible request.
    pub fn try_acquire(&mut self, now: Instant) -> Result<(), Duration> {
        while let Some(&oldest) = self.recent.front() {
            if now.saturating_duration_since(oldest) >= WINDOW {
                self.recent.pop_front();
            } else {
                break;
            }
        }
        let limit = self.limit.get() as usize;
        if self.recent.len() < limit {
            self.recent.push_back(now);
            return Ok(());
        }
        let oldest = self.recent.front().copied().unwrap_or(now);
        Err(WINDOW.saturating_sub(now.saturating_duration_since(oldest)))
    }

    /// Limit per minute.
    pub fn limit(&self) -> RequestsPerMinute {
        self.limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_beyond_the_limit_wait_for_the_window() {
        let start = Instant::now();
        let mut limiter = RequestLimiter::new(RequestsPerMinute::new(2).unwrap());
        assert_eq!(limiter.try_acquire(start), Ok(()));
        assert_eq!(limiter.try_acquire(start + Duration::from_secs(10)), Ok(()));
        let refused = limiter.try_acquire(start + Duration::from_secs(20));
        assert_eq!(refused, Err(Duration::from_secs(40)));
        // The refusal does not count: the first slot frees up at 60 s.
        assert_eq!(limiter.try_acquire(start + Duration::from_secs(60)), Ok(()));
        assert!(
            limiter
                .try_acquire(start + Duration::from_secs(61))
                .is_err()
        );
        assert_eq!(limiter.try_acquire(start + Duration::from_secs(70)), Ok(()));
    }
}
