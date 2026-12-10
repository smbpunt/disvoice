//! Size of the followed source only once stable (pure rule,
//! F121). Resizing the shared window with the mouse changes its size at
//! each frame: following it at once would recreate textures, video processor
//! and encoder, and each viewer's decoder, at each frame. The
//! new size is therefore adopted only when unchanged for [`SETTLE`];
//! meanwhile, the frame is scaled into the current size.

use std::time::Duration;

/// Duration during which a new size must stay the same.
pub(super) const SETTLE: Duration = Duration::from_millis(500);

/// Adopted size, and candidate size since an instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct StableSize {
    adopted: (u32, u32),
    candidate: Option<((u32, u32), Duration)>,
}

impl StableSize {
    pub(super) fn new(size: (u32, u32)) -> Self {
        Self {
            adopted: size,
            candidate: None,
        }
    }

    /// The source is `size` at instant `at`: returns the size to use.
    pub(super) fn observe(&mut self, size: (u32, u32), at: Duration) -> (u32, u32) {
        if size == self.adopted {
            self.candidate = None;
            return self.adopted;
        }
        match self.candidate {
            Some((candidate, since)) if candidate == size => {
                if at.saturating_sub(since) >= SETTLE {
                    self.adopted = size;
                    self.candidate = None;
                }
            }
            _ => self.candidate = Some((size, at)),
        }
        self.adopted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn a_size_is_adopted_only_once_it_stays_the_same_for_500_ms() {
        let mut size = StableSize::new((800, 600));
        // Resizing with the mouse: one size per frame.
        for (step, width) in (801..830).enumerate() {
            let at = ms(step as u64 * 33);
            assert_eq!(size.observe((width, 600), at), (800, 600));
        }
        // The mouse stops at 900 × 700.
        assert_eq!(size.observe((900, 700), ms(1_000)), (800, 600));
        assert_eq!(size.observe((900, 700), ms(1_499)), (800, 600));
        assert_eq!(size.observe((900, 700), ms(1_500)), (900, 700));
        assert_eq!(size.observe((900, 700), ms(1_600)), (900, 700));
    }

    #[test]
    fn going_back_to_the_adopted_size_cancels_the_candidate() {
        let mut size = StableSize::new((800, 600));
        size.observe((900, 700), ms(0));
        assert_eq!(size.observe((800, 600), ms(100)), (800, 600));
        // The count restarts from zero.
        size.observe((900, 700), ms(200));
        assert_eq!(size.observe((900, 700), ms(600)), (800, 600));
        assert_eq!(size.observe((900, 700), ms(700)), (900, 700));
    }
}
