//! When a part of the page asks the server again for what it shows: one request
//! at a time, with a pause between two. Neither network nor clock here.

use std::time::{Duration, Instant};

use super::super::super::member_lists::{PAUSE, RETRY, left_before};
use crate::servers::RequestError;

/// State of the requests of one part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Asking {
    /// To be read, or read again.
    moved: bool,
    /// Ticket of the request on its way.
    sent: Option<u64>,
    /// No request before.
    pause: Option<Instant>,
}

/// What a refusal says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// It is about an older request.
    Old,
    /// The link was cut: nothing to say, it is asked again.
    Cut,
    /// The server could not answer: to be said.
    Said,
}

impl Asking {
    /// To be read at once.
    pub(crate) fn new() -> Self {
        Self {
            moved: true,
            sent: None,
            pause: None,
        }
    }

    /// The answer may be another one by now.
    pub(crate) fn moved(&mut self) {
        self.moved = true;
    }

    /// It is another one, by something done here: read without a pause.
    pub(crate) fn hurry(&mut self) {
        (self.moved, self.pause) = (true, None);
    }

    /// What to send under, if it is time to send.
    pub(crate) fn next(&mut self, now: Instant, ticket: impl FnOnce() -> u64) -> Option<u64> {
        if !self.due_in(now)?.is_zero() {
            return None;
        }
        (self.sent, self.moved) = (Some(ticket()), false);
        self.sent
    }

    /// The server answered.
    pub(crate) fn answered(&mut self, now: Instant) {
        (self.sent, self.pause) = (None, Some(now + PAUSE));
    }

    /// The request `ticket` is refused or lost. Asked again after a while.
    pub(crate) fn refused(&mut self, ticket: u64, error: &RequestError, now: Instant) -> Refusal {
        if self.sent.take_if(|sent| *sent == ticket).is_none() {
            return Refusal::Old;
        }
        self.moved = true;
        let (refusal, wait) = match error {
            RequestError::Interrupted | RequestError::NotConnected => (Refusal::Cut, PAUSE),
            _ => (Refusal::Said, RETRY),
        };
        self.pause = Some(now + wait);
        refusal
    }

    /// Time left before [`Asking::next`] has something to send; `None` if
    /// nothing is to come.
    pub(crate) fn due_in(&self, now: Instant) -> Option<Duration> {
        let waits = self.moved && self.sent.is_none();
        waits.then(|| left_before(self.pause, now))
    }
}
