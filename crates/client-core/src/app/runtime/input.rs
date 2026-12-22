//! Listening to the push-to-talk and priority speaker keys and the shortcuts
//! (F101, F103, F145, F432): the model says what to follow, this module entrusts it to the system
//! listener, which writes the state of the keys into the [`MicKeys`] read by the
//! audio chain and passes the shortcut presses to the engine.
//! Thin layer around an [`InputListener`].

use tokio::sync::mpsc;

use crate::app::model::WatchRequest;
use crate::audio::{InputError, InputListener, MicKeys};
use crate::cut::CutRequests;
use crate::input::{InputSink, Refusals, ShortcutAction};

/// Listener, started only when the model asks.
pub(super) struct InputDriver {
    /// System listener; none where it does not exist.
    listener: Option<Box<dyn InputListener>>,
    keys: MicKeys,
    sink: InputSink,
    hits: mpsc::UnboundedReceiver<ShortcutAction>,
    /// A press was returned by [`Self::next_hit`] and is being handled.
    handling: bool,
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
    pub(super) fn new(listener: Option<Box<dyn InputListener>>, cuts: CutRequests) -> Self {
        let keys = MicKeys::with_cuts(cuts);
        let (sink, hits) = InputSink::new(keys.clone());
        Self {
            listener,
            keys,
            sink,
            hits,
            handling: false,
            current: None,
        }
    }

    /// State of the keys that open the microphone, to give to the audio
    /// chain.
    pub(super) fn keys(&self) -> MicKeys {
        self.keys.clone()
    }

    /// Next press of a followed shortcut. Asking for it means that the
    /// previous one is settled, audio chain included: the cut it announced
    /// ends (F447).
    pub(super) async fn next_hit(&mut self) -> Option<ShortcutAction> {
        if std::mem::take(&mut self.handling) {
            self.sink.press_settled();
        }
        let action = self.hits.recv().await?;
        self.handling = true;
        Some(action)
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
        self.sink.forget_presses(usize::from(self.handling));
    }
}

#[cfg(test)]
mod tests;
