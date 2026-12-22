//! Tests: what a client really sends to its servers, messages and voice
//! frames (F447), counted where they leave the client and not at the
//! server, which may drop them.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use disvoice_protocol::ClientMessage;
use tokio::sync::watch;

use crate::voice::VoiceSession;

/// Record shared by the connections of a manager and the test.
#[derive(Debug, Clone, Default)]
pub(crate) struct SentProbe {
    messages: Arc<Mutex<Vec<ClientMessage>>>,
    /// Send counter of each voice session opened.
    sessions: Arc<Mutex<Vec<watch::Receiver<u64>>>>,
}

impl SentProbe {
    /// Messages sent since the last call, WebSocket pings excluded.
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    pub(crate) fn take_messages(&self) -> Vec<ClientMessage> {
        std::mem::take(&mut *lock(&self.messages))
    }

    /// Voice frames handed to the transport since the launch.
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    pub(crate) fn voice_frames(&self) -> u64 {
        lock(&self.sessions).iter().map(|sent| *sent.borrow()).sum()
    }

    pub(super) fn follow(&self, session: &VoiceSession) {
        lock(&self.sessions).push(session.frames_sent());
    }

    pub(crate) fn record(&self, message: &ClientMessage) {
        lock(&self.messages).push(message.clone());
    }
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}
