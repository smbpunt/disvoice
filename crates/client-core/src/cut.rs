//! Cuts of the microphone announced before the application engine has
//! handled them (F447). The engine applies a cut from its loop, which may
//! be waiting for something else (a device being opened, settings being
//! written, a server being removed). Whoever sees a cut coming therefore
//! announces it here, outside the loop: as long as its [`CutTicket`]
//! lives, the microphone gate, which reads [`CutRequests`] directly, stays
//! closed. The ticket is dropped once the loop has passed the resulting
//! state to the audio chain; lost with its message, it frees the gate by
//! itself.
//!
//! An announcement decides nothing: it only holds the gate closed while the
//! real state is on its way. The gate remains the only judge of the opening.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Announced cuts not yet applied, shared between those who announce them
/// and the microphone gate: a plain counter, read without a lock.
#[derive(Debug, Clone, Default)]
pub(crate) struct CutRequests(Arc<AtomicUsize>);

impl CutRequests {
    /// Announces a possible cut: the gate is closed until the returned
    /// ticket is dropped.
    pub(crate) fn announce(&self) -> CutTicket {
        self.0.fetch_add(1, Ordering::AcqRel);
        CutTicket(Self(Arc::clone(&self.0)))
    }

    /// Is a cut on its way? A `false` guarantees that the orders sent before
    /// the last ticket was dropped are visible to the reader.
    #[cfg_attr(not(feature = "audio"), allow(dead_code))]
    pub(crate) fn pending(&self) -> bool {
        self.0.load(Ordering::Acquire) > 0
    }
}

/// Cut on its way; to drop once the audio chain has received its result.
#[derive(Debug)]
pub(crate) struct CutTicket(CutRequests);

impl Drop for CutTicket {
    fn drop(&mut self) {
        self.0.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F447: the gate is held as long as one ticket lives, and a lost
    /// ticket never leaves the microphone closed.
    #[test]
    fn a_cut_is_pending_until_every_ticket_is_dropped() {
        let cuts = CutRequests::default();
        assert!(!cuts.pending());
        let (first, second) = (cuts.announce(), cuts.clone().announce());
        drop(first);
        assert!(cuts.pending());
        drop(second);
        assert!(!cuts.pending());
    }
}
