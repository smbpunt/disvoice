//! Un seul canal vocal actif à la fois, tous serveurs confondus (F07).
//! Logique pure : dit quel serveur quitter quand on en rejoint un autre.
//! Avec, côté gestionnaire, l'état micro/casque choisi, commun à tous les
//! serveurs (F140).

use disvoice_protocol::{ChannelId, SelfVoice};

use super::ServerManager;
use super::events::ServerId;

impl ServerManager {
    /// Micro et casque choisis (F140), `open` au départ : envoyés dans
    /// chaque `join_voice`, reconnexion comprise, et par `set_self_voice`
    /// au serveur où l'on est assis dès qu'ils changent.
    pub fn set_self_voice(&self, state: SelfVoice) {
        self.self_voice.send_if_modified(|current| {
            let changed = *current != state;
            *current = state;
            changed
        });
    }
}

/// Canal vocal où l'utilisateur veut être, s'il y en a un.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct VoiceTarget {
    current: Option<(ServerId, ChannelId)>,
}

impl VoiceTarget {
    /// Rejoindre `channel` sur `server` ; rend le serveur à quitter d'abord,
    /// s'il est autre. Sur le même serveur, `join_voice` suffit : le
    /// serveur quitte lui-même l'ancien canal.
    pub(crate) fn join(&mut self, server: ServerId, channel: ChannelId) -> Option<ServerId> {
        let leave = self
            .current
            .map(|(previous, _)| previous)
            .filter(|previous| *previous != server);
        self.current = Some((server, channel));
        leave
    }

    /// Quitter le vocal ; rend le serveur à prévenir.
    pub(crate) fn leave(&mut self) -> Option<ServerId> {
        self.current.take().map(|(server, _)| server)
    }

    /// `server` n'a plus de canal vocal (canal supprimé, connexion
    /// arrêtée…) : s'il était la cible, il n'y en a plus.
    pub(crate) fn lost(&mut self, server: ServerId) {
        if self.server() == Some(server) {
            self.current = None;
        }
    }

    /// `server` rouvre sa session dans `channel` (déplacé par un admin,
    /// F110) : s'il est la cible, elle suit ce canal.
    pub(crate) fn moved(&mut self, server: ServerId, channel: ChannelId) {
        if self.server() == Some(server) {
            self.current = Some((server, channel));
        }
    }

    /// Serveur et canal visés.
    pub(crate) fn current(&self) -> Option<(ServerId, ChannelId)> {
        self.current
    }

    /// Serveur visé.
    pub(crate) fn server(&self) -> Option<ServerId> {
        self.current.map(|(server, _)| server)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: u64) -> ChannelId {
        ChannelId::new(id).unwrap()
    }

    const A: ServerId = ServerId(1);
    const B: ServerId = ServerId(2);

    #[test]
    fn joining_another_server_leaves_the_previous_one() {
        let mut target = VoiceTarget::default();
        assert_eq!(target.join(A, channel(1)), None);
        assert_eq!(target.join(B, channel(7)), Some(A));
        assert_eq!(target.current(), Some((B, channel(7))));
    }

    #[test]
    fn moving_on_the_same_server_needs_no_leave() {
        let mut target = VoiceTarget::default();
        target.join(A, channel(1));
        assert_eq!(target.join(A, channel(2)), None);
        assert_eq!(target.current(), Some((A, channel(2))));
    }

    #[test]
    fn a_move_by_an_admin_is_followed_on_the_target_server_only() {
        let mut target = VoiceTarget::default();
        target.join(A, channel(1));
        target.moved(B, channel(5));
        assert_eq!(target.current(), Some((A, channel(1))));
        target.moved(A, channel(2));
        assert_eq!(target.current(), Some((A, channel(2))));
    }

    #[test]
    fn leaving_and_losing_clear_the_target() {
        let mut target = VoiceTarget::default();
        target.join(A, channel(1));
        assert_eq!(target.leave(), Some(A));
        assert_eq!(target.leave(), None);
        target.join(A, channel(1));
        target.lost(B);
        assert_eq!(target.server(), Some(A));
        target.lost(A);
        assert_eq!(target.current(), None);
    }
}
