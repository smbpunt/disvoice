//! Numbered requests to a service thread (pure logic, no COM).
//!
//! A call waits for its answer for a bounded time. An answer that comes too late
//! is not taken for the next call's: each request carries a
//! number, and answers with another number are dropped. A timeout thus does not
//! condemn the thread: the next call waits for its own answer.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

/// Failure of a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CallError {
    /// No answer within the delay; it will be dropped if it comes.
    Late,
    /// The service thread is stopped.
    Stopped,
}

/// Caller side.
pub(super) struct Exchange<Request, Reply> {
    requests: Option<Sender<(u64, Request)>>,
    replies: Receiver<(u64, Reply)>,
    next: u64,
}

/// Service thread side.
pub(super) struct Server<Request, Reply> {
    inbox: Receiver<(u64, Request)>,
    outbox: Sender<(u64, Reply)>,
}

/// The two ends of an exchange.
pub(super) fn exchange<Request, Reply>() -> (Exchange<Request, Reply>, Server<Request, Reply>) {
    let (requests, inbox) = channel();
    let (outbox, replies) = channel();
    (
        Exchange {
            requests: Some(requests),
            replies,
            next: 0,
        },
        Server { inbox, outbox },
    )
}

impl<Request, Reply> Exchange<Request, Reply> {
    /// Sends `request` and waits for its answer at most `timeout`.
    pub(super) fn call(&mut self, request: Request, timeout: Duration) -> Result<Reply, CallError> {
        let id = self.next;
        self.next += 1;
        let sender = self.requests.as_ref().ok_or(CallError::Stopped)?;
        sender.send((id, request)).map_err(|_| CallError::Stopped)?;
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.replies.recv_timeout(left) {
                Ok((answered, reply)) if answered == id => return Ok(reply),
                // Answer to an abandoned call: dropped.
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => return Err(CallError::Late),
                Err(RecvTimeoutError::Disconnected) => return Err(CallError::Stopped),
            }
        }
    }

    /// No more requests: the service thread's loop ends.
    pub(super) fn close(&mut self) {
        self.requests = None;
    }
}

impl<Request, Reply> Server<Request, Reply> {
    /// Serves requests one by one until the caller closes.
    pub(super) fn serve(self, mut handle: impl FnMut(Request) -> Reply) {
        for (id, request) in &self.inbox {
            if self.outbox.send((id, handle(request))).is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_reply_is_dropped_and_the_next_call_gets_its_own() {
        let (mut caller, server) = exchange::<Duration, Duration>();
        let thread = std::thread::spawn(move || {
            server.serve(|pause| {
                std::thread::sleep(pause);
                pause
            });
        });
        let slow = Duration::from_millis(300);
        assert_eq!(
            caller.call(slow, Duration::from_millis(20)),
            Err(CallError::Late)
        );
        // The late answer (300 ms) arrives during this call: dropped.
        let quick = Duration::from_millis(1);
        assert_eq!(caller.call(quick, Duration::from_secs(5)), Ok(quick));
        assert_eq!(caller.call(quick, Duration::from_secs(5)), Ok(quick));
        caller.close();
        thread.join().unwrap();
        assert_eq!(
            caller.call(quick, Duration::from_secs(1)),
            Err(CallError::Stopped)
        );
    }
}
