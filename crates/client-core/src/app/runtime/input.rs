//! Listening to the push-to-talk key and the shortcuts (F101, F103,
//! F145): the model says what to follow, this module entrusts it to the system
//! listener, which writes the key state into the [`KeyState`] read by the
//! audio chain and passes the shortcut presses to the engine.
//! Thin layer around an [`InputListener`].

use tokio::sync::mpsc;

use crate::app::model::WatchRequest;
use crate::audio::{InputError, InputListener, KeyState};
use crate::input::{InputSink, Refusals, ShortcutAction};

/// Listener, started only when the model asks.
pub(super) struct InputDriver {
    /// System listener; none where it does not exist.
    listener: Option<Box<dyn InputListener>>,
    key: KeyState,
    sink: InputSink,
    hits: mpsc::UnboundedReceiver<ShortcutAction>,
    /// Last request tried, and its outcome. A refused request, even
    /// in part, is retried only on a new input (another attempt)
    /// or if what it follows changes.
    current: Option<(WatchRequest, Outcome)>,
}

/// Outcome of a listen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// Everything is followed.
    Watched,
    /// At least one row was refused.
    Refused,
}

impl InputDriver {
    pub(super) fn new(listener: Option<Box<dyn InputListener>>) -> Self {
        let key = KeyState::new();
        let (sink, hits) = InputSink::new(key.clone());
        Self {
            listener,
            key,
            sink,
            hits,
            current: None,
        }
    }

    /// Key state, to give to the audio chain.
    pub(super) fn key(&self) -> KeyState {
        self.key.clone()
    }

    /// Next press of a followed shortcut.
    pub(super) async fn next_hit(&mut self) -> Option<ShortcutAction> {
        self.hits.recv().await
    }

    /// Follows what is requested (or nothing any more); returns the refusals of a
    /// new listen, if there was one.
    pub(super) fn reconcile(&mut self, wanted: Option<&WatchRequest>) -> Option<Refusals> {
        let Some(request) = wanted else {
            self.stop();
            return None;
        };
        if let Some((current, outcome)) = &self.current
            && current.list == request.list
            && (*outcome == Outcome::Watched || current.attempt == request.attempt)
        {
            return None;
        }
        self.stop();
        let refusals = match self.listener.as_mut() {
            Some(listener) => listener.watch(&request.list, self.sink.clone()),
            None => request
                .list
                .lines()
                .map(|line| (line, InputError::Unavailable))
                .collect(),
        };
        let outcome = if refusals.is_empty() {
            Outcome::Watched
        } else {
            Outcome::Refused
        };
        self.current = Some((request.clone(), outcome));
        Some(refusals)
    }

    /// Stops the listening, then writes "released" everywhere and forgets the pending
    /// presses: in that order, a late press from the old listen
    /// can neither leave the key pressed nor toggle the microphone.
    fn stop(&mut self) {
        if self.current.take().is_some()
            && let Some(listener) = self.listener.as_mut()
        {
            listener.unwatch();
        }
        self.sink.release_all();
        while self.hits.try_recv().is_ok() {}
    }
}

#[cfg(test)]
mod tests;
