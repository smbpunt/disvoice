//! Démultiplexage des datagrammes UDP entre les sessions WebRTC : logique
//! pure. Une adresse source déjà reconnue est retrouvée directement ; une
//! nouvelle adresse est proposée aux sessions une à une (STUN identifié par
//! son `ufrag`, ou candidat distant connu), puis mémorisée.

use std::collections::HashMap;
use std::hash::Hash;
use std::net::SocketAddr;

/// Adresses sources connues et la session qui les a acceptées.
#[derive(Debug)]
pub(crate) struct Demux<K> {
    known: HashMap<SocketAddr, K>,
}

impl<K> Default for Demux<K> {
    fn default() -> Self {
        Self {
            known: HashMap::new(),
        }
    }
}

impl<K: Copy + Eq + Hash> Demux<K> {
    /// Session destinataire d'un datagramme venu de `source`. `accepts`
    /// dit si une session reconnaît le datagramme ; `sessions` liste les
    /// sessions existantes.
    pub(crate) fn route(
        &mut self,
        source: SocketAddr,
        sessions: impl IntoIterator<Item = K>,
        accepts: impl Fn(K) -> bool,
    ) -> Option<K> {
        if let Some(key) = self.known.get(&source).copied() {
            if accepts(key) {
                return Some(key);
            }
            self.known.remove(&source);
        }
        let key = sessions.into_iter().find(|key| accepts(*key))?;
        self.known.insert(source, key);
        Some(key)
    }

    /// Oublie les adresses d'une session fermée.
    pub(crate) fn forget(&mut self, key: K) {
        self.known.retain(|_, known| *known != key);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn addr(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    #[test]
    fn first_packet_scans_then_address_is_remembered() {
        let mut demux = Demux::default();
        let asked = Cell::new(0);
        let accepts = |key: u32| {
            asked.set(asked.get() + 1);
            key == 2
        };
        assert_eq!(demux.route(addr(1), [1, 2, 3], accepts), Some(2));
        assert_eq!(asked.get(), 2);
        asked.set(0);
        assert_eq!(demux.route(addr(1), [1, 2, 3], accepts), Some(2));
        assert_eq!(asked.get(), 1, "adresse connue : une seule question");
    }

    #[test]
    fn unknown_datagram_is_dropped() {
        let mut demux: Demux<u32> = Demux::default();
        assert_eq!(demux.route(addr(1), [1, 2], |_| false), None);
    }

    #[test]
    fn forgotten_session_is_no_longer_routed() {
        let mut demux = Demux::default();
        assert_eq!(demux.route(addr(1), [7], |key| key == 7), Some(7));
        demux.forget(7);
        assert_eq!(demux.route(addr(1), [8], |key| key == 8), Some(8));
        // Une adresse reprise par une autre session est réapprise.
        assert_eq!(demux.route(addr(1), [8, 9], |key| key == 9), Some(9));
    }
}
