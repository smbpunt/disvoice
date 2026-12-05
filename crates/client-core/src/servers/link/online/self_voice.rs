//! Micro et casque annoncés au serveur (F140). La connexion compare l'état
//! choisi au dernier état que le serveur a annoncé pour nous
//! (`voice_joined`, `self_voice_changed`) et envoie `set_self_voice` tant
//! qu'ils diffèrent : l'état final est toujours celui choisi, même quand
//! les bascules croisent un changement de canal, un déplacement par un
//! admin ou un `join_voice` en attente.

use disvoice_protocol::{ClientMessage, SelfVoice};

use super::Online;
use super::pending::Pending;
use crate::connection::ConnectionError;

/// Faut-il envoyer `set_self_voice` ? Seulement si l'on veut être en vocal
/// sur ce serveur, qu'on y est assis (`known` : notre état annoncé par le
/// serveur) et que cet état n'est pas celui choisi. Pas assis : le
/// prochain `voice_joined` relance la comparaison.
pub(super) fn needs_announce(
    chosen: SelfVoice,
    known: Option<SelfVoice>,
    wants_voice: bool,
) -> bool {
    wants_voice && known.is_some_and(|known| known != chosen)
}

impl Online<'_> {
    /// Après un changement de l'état choisi ou de celui annoncé par le
    /// serveur : envoie l'état choisi s'il le faut.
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

    /// Micro et casque choisis en ce moment.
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

    /// Simule ce que fait la connexion : chaque événement relance la
    /// décision ; un envoi est noté.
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

    /// Deux serveurs, vocal sur un seul : l'autre connexion n'est ni assise
    /// ni en attente de vocal, elle n'envoie rien.
    #[test]
    fn nothing_is_sent_outside_the_voice() {
        assert!(!needs_announce(Muted, None, false));
        assert!(!needs_announce(Muted, None, true));
        // Vocal quitté, départ pas encore annoncé.
        assert!(!needs_announce(Muted, Some(Open), false));
    }

    /// Bob, assis dans A micro ouvert, rejoint B ; il coupe puis rouvre son
    /// micro pendant le changement. Le serveur a noté « coupé » pour B : il
    /// faut le corriger, sans quoi Bob paraît coupé alors qu'il parle.
    #[test]
    fn two_toggles_while_changing_channel_converge() {
        let mut link = Link::seated(1, Open);
        link.seat.will_move(); // join_voice(B, open) envoyé
        link.choose(Muted); // encore assis dans A : envoyé
        assert_eq!(link.sent, [Muted]);
        link.left(); // voice_left(A)
        link.choose(Open); // pas assis : rien
        link.joined(2, Open); // voice_joined(B, open) : égal au choix
        assert_eq!(link.sent, [Muted]);
        link.changed(Muted); // l'envoi d'avant, appliqué à B
        assert_eq!(link.sent, [Muted, Open]);
        link.changed(Open);
        assert_eq!(link.sent, [Muted, Open]);
    }

    /// Déplacé par un admin : l'état est gardé par le serveur, rien à
    /// envoyer ; une bascule pendant le déplacement est rattrapée.
    #[test]
    fn a_move_by_an_admin_keeps_or_catches_up_the_state() {
        let mut link = Link::seated(1, Muted);
        link.seat.will_move();
        link.left();
        link.joined(2, Muted);
        assert!(link.sent.is_empty());

        link.seat.will_move();
        link.left();
        link.choose(Open); // pendant le déplacement
        assert!(link.sent.is_empty());
        link.joined(3, Muted);
        assert_eq!(link.sent, [Open]);
    }

    /// Bascule pendant un `join_voice` en attente : rattrapée à l'arrivée.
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
