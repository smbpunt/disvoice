//! System idle reading for the automatic "Away" (F288, F289, F292): the
//! [`IdleSource`] of each system, read on demand, without an observer, a
//! hidden window or a permission request (T99).
//!
//! - macOS: time since the last input event of the session
//!   (`CGEventSourceSecondsSinceLastEventType`), lock read in the session
//!   dictionary, sleeping screen read on the main display.
//! - Windows: `GetLastInputInfo` and the lock state of the session
//!   (`WTSQuerySessionInformationW`). A sleeping screen cannot be read
//!   without a window there: only the lock and the delay apply.
//! - Other systems: always unavailable, and not supported (F292).
//!
//! Only an unreadable idle time makes a reading unavailable; an unreadable
//! lock state counts as unlocked.
//!
//! The pure translation of what the system gives is here, tested on every
//! system; the rule itself lives in `disvoice-client-core`.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(not(any(target_os = "macos", windows)), test))]
mod unavailable;
#[cfg(windows)]
mod windows;

#[cfg(any(target_os = "macos", windows, test))]
use std::time::Duration;

use disvoice_client_core::presence::IdleSource;
#[cfg(any(target_os = "macos", windows, test))]
use disvoice_client_core::presence::{IdleReading, SessionState};

/// Is the screen locked, or the main display asleep? The windows of the client
/// are then out of sight (T177).
#[cfg(target_os = "macos")]
pub(crate) fn screen_off() -> bool {
    macos::screen_off()
}

/// Idle source of this system; on a system with no implementation, one
/// that always reads [`IdleReading::Unavailable`](disvoice_client_core::presence::IdleReading::Unavailable).
pub fn idle_source() -> Box<dyn IdleSource> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacIdle)
    }
    #[cfg(windows)]
    {
        Box::new(windows::WindowsIdle)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Box::new(unavailable::Unavailable)
    }
}

/// Reading from what the system gave. Only an unreadable idle time makes
/// the reading unavailable: an unreadable lock state (a passing failure of
/// the session query) counts as unlocked, so that an idle member does not
/// flicker back to "Online" for one reading. A locked screen wins over a
/// sleeping one (both mean "Away").
#[cfg(any(target_os = "macos", windows, test))]
fn reading(idle: Option<Duration>, locked: Option<bool>, display_asleep: bool) -> IdleReading {
    let Some(idle) = idle else {
        return IdleReading::Unavailable;
    };
    let session = if locked == Some(true) {
        SessionState::Locked
    } else if display_asleep {
        SessionState::DisplayAsleep
    } else {
        SessionState::Active
    };
    IdleReading::Available { idle, session }
}

/// Idle time from a number of seconds as macOS gives it: a negative,
/// infinite or NaN value is unreadable.
#[cfg(any(target_os = "macos", test))]
fn idle_from_seconds(seconds: f64) -> Option<Duration> {
    Duration::try_from_secs_f64(seconds).ok()
}

/// Above this gap, the last input is taken as later than the tick read
/// after it (2^31 ms, about 24.9 days).
#[cfg(any(windows, test))]
const MAX_TICK_GAP_MS: u32 = 1 << 31;

/// Idle time from the tick count of now and that of the last input, as
/// Windows gives them. The last input is a 32-bit tick count: the
/// subtraction is done on 32 bits, so that the wrap-around every 49.7 days
/// does not give a huge idle time. A gap above 2^31 ms means the last input
/// came after the tick was read (a race of a millisecond): it counts as no
/// idle time, never as 49.7 days.
#[cfg(any(windows, test))]
fn idle_since(now_ms: u64, last_input_ms: u32) -> Duration {
    // Truncation wanted: only the low 32 bits are compared.
    let now = now_ms as u32;
    let gap = now.wrapping_sub(last_input_ms);
    if gap > MAX_TICK_GAP_MS {
        return Duration::ZERO;
    }
    Duration::from_millis(u64::from(gap))
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDLE: Duration = Duration::from_secs(1_200);

    fn available(session: SessionState) -> IdleReading {
        IdleReading::Available {
            idle: IDLE,
            session,
        }
    }

    /// F289: every combination of lock and screen, with a readable idle
    /// time; the lock wins over the sleeping screen, and an unreadable lock
    /// counts as unlocked (the idle time is kept).
    #[test]
    fn a_readable_idle_time_is_kept_whatever_the_session() {
        let cases = [
            (Some(false), false, SessionState::Active),
            (Some(false), true, SessionState::DisplayAsleep),
            (Some(true), false, SessionState::Locked),
            (Some(true), true, SessionState::Locked),
            (None, false, SessionState::Active),
            (None, true, SessionState::DisplayAsleep),
        ];
        for (locked, asleep, session) in cases {
            assert_eq!(
                reading(Some(IDLE), locked, asleep),
                available(session),
                "{locked:?} {asleep}"
            );
        }
    }

    /// F292: an unreadable idle time makes the reading unavailable, whatever
    /// the session.
    #[test]
    fn an_unreadable_idle_time_is_unavailable() {
        for locked in [Some(false), Some(true), None] {
            for asleep in [false, true] {
                assert_eq!(reading(None, locked, asleep), IdleReading::Unavailable);
            }
        }
    }

    /// Only a finite, non-negative number of seconds is an idle time.
    #[test]
    fn unreadable_seconds_are_rejected() {
        assert_eq!(idle_from_seconds(12.5), Some(Duration::from_millis(12_500)));
        assert_eq!(idle_from_seconds(0.0), Some(Duration::ZERO));
        for seconds in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            assert_eq!(idle_from_seconds(seconds), None, "{seconds}");
        }
    }

    /// A last input a millisecond later than the tick read after it gives no
    /// idle time, not 49.7 days; up to 2^31 ms, the gap is an idle time.
    #[test]
    fn a_last_input_after_the_tick_is_no_idle_time() {
        assert_eq!(idle_since(1_000, 1_001), Duration::ZERO);
        assert_eq!(idle_since(0, 1), Duration::ZERO);
        let gap = u64::from(MAX_TICK_GAP_MS);
        assert_eq!(idle_since(gap, 0), Duration::from_millis(gap));
        assert_eq!(idle_since(gap + 1, 0), Duration::ZERO);
    }

    /// The 32-bit tick count of Windows wraps every 49.7 days: the idle time
    /// stays right across the wrap.
    #[test]
    fn idle_time_survives_the_tick_wrap() {
        assert_eq!(idle_since(10_000, 4_000), Duration::from_secs(6));
        assert_eq!(idle_since(0, 0), Duration::ZERO);
        let after_wrap = (1u64 << 32) + 1_000;
        assert_eq!(
            idle_since(after_wrap, u32::MAX - 999),
            Duration::from_secs(2)
        );
        let many_wraps = (5u64 << 32) + 500;
        assert_eq!(idle_since(many_wraps, 200), Duration::from_millis(300));
    }

    /// The source of this system reads without panicking, and says it is
    /// supported on macOS and Windows only (F292).
    #[test]
    fn this_system_source_reads() {
        let source = idle_source();
        let _reading = source.read();
        assert_eq!(source.supported(), cfg!(any(target_os = "macos", windows)));
    }
}
