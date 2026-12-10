//! Times and sizes in Media Foundation format (pure functions):
//! 100 ns units, pairs of `u32` stored in a `u64`.

use std::time::Duration;

/// Media Foundation units per second (100 ns).
const TICKS_PER_SECOND: u64 = 10_000_000;

/// Two `u32` in a `u64` (size, frame rate of a media type).
pub(super) fn pack(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

/// The two `u32` of a `u64` (high part, low part).
pub(super) fn unpack(packed: u64) -> (u32, u32) {
    ((packed >> 32) as u32, packed as u32)
}

/// Instant in 100 ns units.
pub(super) fn to_ticks(time: Duration) -> i64 {
    i64::try_from(time.as_nanos() / 100).unwrap_or(i64::MAX)
}

/// Instant from 100 ns units (negative: zero).
pub(super) fn from_ticks(ticks: i64) -> Duration {
    Duration::from_nanos(u64::try_from(ticks).unwrap_or(0).saturating_mul(100))
}

/// Duration of a frame at `frame_rate` frames per second, in 100 ns.
pub(super) fn frame_ticks(frame_rate: u32) -> i64 {
    (TICKS_PER_SECOND / u64::from(frame_rate.max(1))) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_times_round_trip() {
        assert_eq!(pack(1920, 1080), 1920 << 32 | 1080);
        assert_eq!(unpack(pack(1920, 1088)), (1920, 1088));
        assert_eq!(to_ticks(Duration::from_millis(40)), 400_000);
        assert_eq!(from_ticks(400_000), Duration::from_millis(40));
        assert_eq!(from_ticks(-5), Duration::ZERO);
        assert_eq!(to_ticks(Duration::MAX), i64::MAX);
        assert_eq!(frame_ticks(30), 333_333);
        assert_eq!(
            frame_ticks(0),
            10_000_000,
            "zero frame rate: one per second"
        );
    }
}
