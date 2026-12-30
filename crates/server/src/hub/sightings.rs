//! What the registry says of the comings and goings of the members (F586):
//! who was just seen, and when. It only sends it: whoever logs and writes it
//! is never waited for.

use std::sync::Arc;

use disvoice_protocol::{Nickname, Timestamp, UserId};
use tokio::sync::mpsc;

use crate::clock::Clock;

/// How a member was just seen. An invisible session is never seen: turning
/// invisible is a departure, coming back from it an arrival.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Passage {
    /// Connected, or no longer invisible.
    Arrival,
    /// Disconnected, whatever the cause, or now invisible.
    Departure,
}

/// A member seen by the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sighting {
    /// Who.
    pub(crate) user_id: UserId,
    /// Their nickname at that time.
    pub(crate) nickname: Nickname,
    /// How.
    pub(crate) passage: Passage,
}

/// What became of the offline members, for the others. Not told by the
/// passages: an invisible member seated in voice is still shown, and is
/// offline once they leave it, long after their departure was noted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum OfflineMembers {
    /// Nobody more among them.
    #[default]
    Same,
    /// Someone the others saw is now among them: `user_disconnected` told it.
    Joined,
}

impl OfflineMembers {
    /// What became of them in two times.
    pub(crate) fn and(self, next: Self) -> Self {
        match (self, next) {
            (Self::Same, Self::Same) => Self::Same,
            (Self::Joined, _) | (_, Self::Joined) => Self::Joined,
        }
    }
}

/// What one command of the registry made seen; never empty.
#[derive(Debug)]
pub(crate) struct Sightings {
    /// When.
    pub(crate) at: Timestamp,
    /// Who was seen, in order.
    pub(crate) seen: Vec<Sighting>,
    /// Is anyone offline because of it?
    pub(crate) offline: OfflineMembers,
}

/// Where the sightings go, in the order of the commands.
pub(super) struct SightingOutlet {
    clock: Arc<dyn Clock>,
    /// Unbounded, since the registry must not wait: a session gives few
    /// sightings, its requests being slowed down. `None` once closed.
    sender: Option<mpsc::UnboundedSender<Sightings>>,
}

impl SightingOutlet {
    pub(super) fn new(clock: Arc<dyn Clock>) -> (Self, mpsc::UnboundedReceiver<Sightings>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        let sender = Some(sender);
        (Self { clock, sender }, receiver)
    }

    /// Dates and sends what a command just made seen.
    pub(super) fn send(&self, seen: Vec<Sighting>, offline: OfflineMembers) {
        if seen.is_empty() && offline == OfflineMembers::Same {
            return;
        }
        if let Some(sender) = &self.sender {
            let at = self.clock.now();
            // Gone: nobody notes them.
            let _ = sender.send(Sightings { at, seen, offline });
        }
    }

    pub(super) fn is_closed(&self) -> bool {
        self.sender.is_none()
    }

    /// Nothing more is sent: the receiver ends once it has read the rest.
    pub(super) fn close(&mut self) {
        self.sender = None;
    }
}
