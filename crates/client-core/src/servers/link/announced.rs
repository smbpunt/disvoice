//! The status a connection believes the server holds for its session
//! (F284, F287): set by `auth`, then by each `set_status` sent. A refused
//! `set_status` leaves it unknown, so that the next change or the next
//! connection sends the status of the moment again, once.

use disvoice_protocol::Status;

/// Status announced to the server; `None`: unknown since a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Announced(Option<Status>);

impl Announced {
    /// Status sent in `auth`.
    pub(super) fn in_auth(status: Status) -> Self {
        Self(Some(status))
    }

    /// The status to send for `chosen`, if the server may not hold it yet;
    /// it counts as announced from now on.
    pub(super) fn announce(&mut self, chosen: Status) -> Option<Status> {
        if self.0 == Some(chosen) {
            return None;
        }
        self.0 = Some(chosen);
        Some(chosen)
    }

    /// `set_status` to `status` refused: what the server holds is unknown,
    /// unless another status was sent since.
    pub(super) fn refused(&mut self, status: Status) {
        if self.0 == Some(status) {
            self.0 = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_already_in_auth_is_not_sent_again() {
        let mut announced = Announced::in_auth(Status::Invisible);
        assert_eq!(announced.announce(Status::Invisible), None);
    }

    /// A change made while connecting is caught up once, however many
    /// times the connection looks.
    #[test]
    fn a_change_is_sent_once() {
        let mut announced = Announced::in_auth(Status::Online);
        assert_eq!(
            announced.announce(Status::DoNotDisturb),
            Some(Status::DoNotDisturb)
        );
        assert_eq!(announced.announce(Status::DoNotDisturb), None);
    }

    /// A refused status is sent again at the next look, once.
    #[test]
    fn a_refused_status_is_sent_again_once() {
        let mut announced = Announced::in_auth(Status::Online);
        assert_eq!(announced.announce(Status::Away), Some(Status::Away));
        announced.refused(Status::Away);
        assert_eq!(announced.announce(Status::Away), Some(Status::Away));
        assert_eq!(announced.announce(Status::Away), None);
    }

    /// The refusal of an older status does not forget a newer one.
    #[test]
    fn a_late_refusal_keeps_the_newer_status() {
        let mut announced = Announced::in_auth(Status::Online);
        announced.announce(Status::Away);
        announced.announce(Status::DoNotDisturb);
        announced.refused(Status::Away);
        assert_eq!(announced.announce(Status::DoNotDisturb), None);
    }
}
