//! What leaves for the servers, seen from the outside: the announced cuts
//! of the microphone (F447) and, in tests, the record of what is sent.

use super::ServerManager;
use crate::cut::CutRequests;

impl ServerManager {
    /// Announced cuts of the microphone: a connection announces that of an
    /// admin as soon as it receives it, without waiting for the reader of
    /// the events. To give to the microphone gate.
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    pub(crate) fn cuts(&self) -> CutRequests {
        self.shared.cuts.clone()
    }

    /// Takes over from `previous`, before any connection: the microphone
    /// gate and those who announce cuts keep the counter they already read.
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    pub(crate) fn take_over(&mut self, previous: &Self) {
        self.shared.cuts = previous.shared.cuts.clone();
        #[cfg(test)]
        {
            self.shared.probe = previous.shared.probe.clone();
        }
    }

    /// Record of what the connections send (tests).
    #[cfg(test)]
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    pub(crate) fn sent_probe(&self) -> super::SentProbe {
        self.shared.probe.clone()
    }
}
