//! Requêtes numérotées vers un fil de service (logique pure, sans COM).
//!
//! Un appel attend sa réponse un temps borné. Une réponse venue trop tard
//! n'est pas prise pour celle de l'appel suivant : chaque requête porte un
//! numéro, et les réponses d'un autre numéro sont jetées. Un dépassement ne
//! condamne donc pas le fil : l'appel suivant attend sa propre réponse.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

/// Échec d'un appel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CallError {
    /// Pas de réponse dans le délai ; elle sera jetée si elle vient.
    Late,
    /// Le fil de service est arrêté.
    Stopped,
}

/// Côté appelant.
pub(super) struct Exchange<Request, Reply> {
    requests: Option<Sender<(u64, Request)>>,
    replies: Receiver<(u64, Reply)>,
    next: u64,
}

/// Côté fil de service.
pub(super) struct Server<Request, Reply> {
    inbox: Receiver<(u64, Request)>,
    outbox: Sender<(u64, Reply)>,
}

/// Les deux bouts d'un échange.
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
    /// Envoie `request` et attend sa réponse au plus `timeout`.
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
                // Réponse d'un appel abandonné : jetée.
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => return Err(CallError::Late),
                Err(RecvTimeoutError::Disconnected) => return Err(CallError::Stopped),
            }
        }
    }

    /// Plus aucune requête : la boucle du fil de service se termine.
    pub(super) fn close(&mut self) {
        self.requests = None;
    }
}

impl<Request, Reply> Server<Request, Reply> {
    /// Sert les requêtes une à une jusqu'à la fermeture de l'appelant.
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
        // La réponse en retard (300 ms) arrive pendant cet appel : jetée.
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
