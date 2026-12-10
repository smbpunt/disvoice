//! Microphone and headset announced to the server (F140). The connection compares the
//! chosen state with the last state the server announced for us
//! (`voice_joined`, `self_voice_changed`) and sends `set_self_voice` as long
//! as they differ: the final state is always the chosen one, even when
//! toggles cross a channel change, a move by an
//! admin or a pending `join_voice`.

use disvoice_protocol::{ClientMessage, SelfVoice};

use super::Online;
use super::pending::Pending;
use crate::connection::ConnectionError;

/// Should `set_self_voice` be sent? Only if we want to be in voice
/// on this server, are seated there (`known`: our state announced by the
/// server) and that state is not the chosen one. Not seated: the
/// next `voice_joined` restarts the comparison.
pub(super) fn needs_announce(
    chosen: SelfVoice,
    known: Option<SelfVoice>,
    wants_voice: bool,
) -> bool {
    wants_voice && known.is_some_and(|known| known != chosen)
}

impl Online<'_> {
    /// After a change of the chosen state or of the one announced by the
    /// server: sends the chosen state if needed.
    pub(super) async fn announce_self_voice(&mut self) -> Result<(), ConnectionError> {
        let chosen = self.chosen_self_voice();
        let wants_voice = self.link.desired_voice.is_some();
        if !needs_announce(chosen, self.seat.known_self_voice(), wants_voice) {
            return Ok(());
        }
        let request_id = self
            .connection
            .send(ClientMessage::SetSelfVoice { state: chosen })
            .await?;
        self.pending.insert(request_id, Pending::SelfVoice);
        Ok(())
    }

    /// Microphone and headset chosen at the moment.
    pub(super) fn chosen_self_voice(&self) -> SelfVoice {
        *self.link.shared.self_voice.borrow()
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::ChannelId;

    use super::*;
    use crate::servers::link::voice::Seat;
    use SelfVoice::{Muted, Open};

    fn channel(id: u64) -> ChannelId {
        ChannelId::new(id).unwrap()
    }

    /// Simulates what the connection does: each event restarts the
    /// decision; a send is noted.
    struct Link {
        seat: Seat,
        chosen: SelfVoice,
        wants_voice: bool,
        sent: Vec<SelfVoice>,
    }

    impl Link {
        fn seated(channel_id: u64, state: SelfVoice) -> Self {
            Self {
                seat: Seat::new(Some((channel(channel_id), state))),
                chosen: state,
                wants_voice: true,
                sent: Vec::new(),
            }
        }

        fn decide(&mut self) {
            if needs_announce(self.chosen, self.seat.known_self_voice(), self.wants_voice) {
                self.sent.push(self.chosen);
            }
        }

        fn choose(&mut self, state: SelfVoice) {
            self.chosen = state;
            self.decide();
        }

        fn joined(&mut self, channel_id: u64, state: SelfVoice) {
            self.seat.joined(channel(channel_id), state);
            self.decide();
        }

        fn changed(&mut self, state: SelfVoice) {
            self.seat.self_voice_changed(state);
            self.decide();
        }

        fn left(&mut self) {
            self.seat.left();
        }
    }

    #[test]
    fn nothing_is_sent_when_the_server_already_knows() {
        assert!(!needs_announce(Muted, Some(Muted), true));
        assert!(needs_announce(Muted, Some(Open), true));
    }

    /// Two servers, voice on only one: the other connection is neither seated
    /// nor waiting for voice, it sends nothing.
    #[test]
    fn nothing_is_sent_outside_the_voice() {
        assert!(!needs_announce(Muted, None, false));
        assert!(!needs_announce(Muted, None, true));
        // Voice left, departure not announced yet.
        assert!(!needs_announce(Muted, Some(Open), false));
    }

    /// Bob, seated in A with microphone open, joins B; he mutes then reopens his
    /// microphone during the change. The server noted "muted" for B: it
    /// must be corrected, otherwise Bob appears muted while he speaks.
    #[test]
    fn two_toggles_while_changing_channel_converge() {
        let mut link = Link::seated(1, Open);
        link.seat.will_move(); // join_voice(B, open) sent
        link.choose(Muted); // still seated in A: sent
        assert_eq!(link.sent, [Muted]);
        link.left(); // voice_left(A)
        link.choose(Open); // not seated: nothing
        link.joined(2, Open); // voice_joined(B, open): equal to the choice
        assert_eq!(link.sent, [Muted]);
        link.changed(Muted); // the earlier send, applied to B
        assert_eq!(link.sent, [Muted, Open]);
        link.changed(Open);
        assert_eq!(link.sent, [Muted, Open]);
    }

    /// Moved by an admin: the state is kept by the server, nothing to
    /// send; a toggle during the move is caught up.
    #[test]
    fn a_move_by_an_admin_keeps_or_catches_up_the_state() {
        let mut link = Link::seated(1, Muted);
        link.seat.will_move();
        link.left();
        link.joined(2, Muted);
        assert!(link.sent.is_empty());

        link.seat.will_move();
        link.left();
        link.choose(Open); // during the move
        assert!(link.sent.is_empty());
        link.joined(3, Muted);
        assert_eq!(link.sent, [Open]);
    }

    /// Toggle during a pending `join_voice`: caught up on arrival.
    #[test]
    fn a_toggle_during_a_pending_join_is_caught_up() {
        let mut link = Link {
            seat: Seat::new(None),
            chosen: Open,
            wants_voice: true,
            sent: Vec::new(),
        };
        link.choose(Muted);
        assert!(link.sent.is_empty());
        link.joined(1, Open);
        assert_eq!(link.sent, [Muted]);
        link.joined(1, Muted);
        assert_eq!(link.sent, [Muted]);
    }
}
