//! Démultiplexage des datagrammes UDP entre les sessions WebRTC, par
//! (utilisateur, session) : logique pure. Le premier paquet STUN d'une
//! adresse porte, dans son attribut USERNAME, le `ufrag` ICE du serveur
//! (« serveur:client »), qui désigne la session ; l'adresse est ensuite
//! mémorisée pour DTLS, SRTP et SRTCP. La session vérifie elle-même
//! l'intégrité du STUN : un paquet mal routé y est rejeté.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Instant;

use disvoice_protocol::{MediaSession, UserId};

/// Session WebRTC destinataire : celle d'un utilisateur, voix ou écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct RouteKey {
    /// Utilisateur.
    pub(crate) user: UserId,
    /// Session vocale ou session des partages d'écran.
    pub(crate) session: MediaSession,
}

/// Changement de la table de routage, demandé par la tâche qui possède
/// la session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RouteChange {
    /// Une session s'ouvre (ou a renouvelé ses identifiants ICE) : ses
    /// paquets STUN portent ce `ufrag`.
    Register(String, RouteKey),
    /// Une session est fermée : son `ufrag` et ses adresses sont oubliés.
    Forget(RouteKey),
}

/// Datagramme reçu, remis à la tâche de sa session.
#[derive(Debug)]
pub(crate) struct Datagram {
    /// Utilisateur dont la session est destinataire.
    pub(crate) user: UserId,
    /// Instant de réception.
    pub(crate) at: Instant,
    /// Adresse source.
    pub(crate) source: SocketAddr,
    /// Contenu.
    pub(crate) data: Vec<u8>,
}

/// Table de routage de la boucle de réception.
#[derive(Debug, Default)]
pub(crate) struct Demux {
    ufrags: HashMap<String, RouteKey>,
    known: HashMap<SocketAddr, RouteKey>,
}

impl Demux {
    /// Applique un changement de la table.
    pub(crate) fn apply(&mut self, change: RouteChange) {
        match change {
            RouteChange::Register(ufrag, key) => {
                self.ufrags.retain(|_, known| *known != key);
                self.ufrags.insert(ufrag, key);
            }
            RouteChange::Forget(key) => {
                self.ufrags.retain(|_, known| *known != key);
                self.known.retain(|_, known| *known != key);
            }
        }
    }

    /// Session destinataire d'un datagramme venu de `source` : par le
    /// `ufrag` d'un paquet STUN (l'adresse est alors mémorisée), sinon par
    /// l'adresse déjà connue.
    pub(crate) fn route(&mut self, source: SocketAddr, data: &[u8]) -> Option<RouteKey> {
        let by_stun = stun_server_ufrag(data).and_then(|ufrag| self.ufrags.get(ufrag).copied());
        match by_stun {
            Some(key) => {
                self.known.insert(source, key);
                Some(key)
            }
            None => self.known.get(&source).copied(),
        }
    }
}

/// Cookie magique d'un message STUN (RFC 5389).
const STUN_MAGIC: [u8; 4] = [0x21, 0x12, 0xA4, 0x42];

/// Attribut USERNAME.
const STUN_USERNAME: u16 = 0x0006;

/// `ufrag` du serveur dans un message STUN (USERNAME = « serveur:client ») ;
/// `None` si le datagramme n'est pas du STUN ou n'a pas d'USERNAME.
pub(crate) fn stun_server_ufrag(data: &[u8]) -> Option<&str> {
    let header = data.get(..20)?;
    if header[0] & 0xC0 != 0 || header[4..8] != STUN_MAGIC {
        return None;
    }
    let mut position = 20;
    while let Some(attribute) = data.get(position..position + 4) {
        let kind = u16::from_be_bytes([attribute[0], attribute[1]]);
        let length = usize::from(u16::from_be_bytes([attribute[2], attribute[3]]));
        let value = data.get(position + 4..position + 4 + length)?;
        if kind == STUN_USERNAME {
            return std::str::from_utf8(value).ok()?.split(':').next();
        }
        // Les attributs sont alignés sur 4 octets.
        position += 4 + length.div_ceil(4) * 4;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    fn key(user: u64, session: MediaSession) -> RouteKey {
        RouteKey {
            user: UserId::new(user).unwrap(),
            session,
        }
    }

    /// Requête STUN minimale avec un attribut USERNAME (précédé d'un autre
    /// attribut de longueur non alignée).
    fn stun(username: &str) -> Vec<u8> {
        let mut attributes = Vec::new();
        attributes.extend_from_slice(&[0x80, 0x22, 0x00, 0x03, b'a', b'b', b'c', 0]);
        attributes.extend_from_slice(&STUN_USERNAME.to_be_bytes());
        let length = u16::try_from(username.len()).unwrap();
        attributes.extend_from_slice(&length.to_be_bytes());
        attributes.extend_from_slice(username.as_bytes());
        attributes.resize(attributes.len().div_ceil(4) * 4, 0);
        let mut message = vec![0x00, 0x01];
        message.extend_from_slice(&u16::try_from(attributes.len()).unwrap().to_be_bytes());
        message.extend_from_slice(&STUN_MAGIC);
        message.extend_from_slice(&[7; 12]);
        message.extend_from_slice(&attributes);
        message
    }

    #[test]
    fn stun_username_gives_the_server_ufrag() {
        assert_eq!(stun_server_ufrag(&stun("srv1:cli")), Some("srv1"));
        assert_eq!(stun_server_ufrag(b"pas du stun"), None);
        // DTLS (premier octet 20 à 63) ou RTP (128 à 191) : pas du STUN.
        let mut rtp = stun("srv1:cli");
        rtp[0] = 0x80;
        assert_eq!(stun_server_ufrag(&rtp), None);
        // Attribut tronqué : rien plutôt qu'une lecture hors limites.
        let full = stun("srv1:cli");
        assert_eq!(stun_server_ufrag(&full[..full.len() - 6]), None);
    }

    #[test]
    fn first_stun_routes_by_session_then_address_is_remembered() {
        let mut demux = Demux::default();
        let voice = key(1, MediaSession::Voice);
        let screen = key(1, MediaSession::Screen);
        demux.apply(RouteChange::Register("voix".into(), voice));
        demux.apply(RouteChange::Register("ecran".into(), screen));
        assert_eq!(demux.route(addr(1), b"dtls avant stun"), None);
        assert_eq!(demux.route(addr(1), &stun("voix:a")), Some(voice));
        assert_eq!(demux.route(addr(2), &stun("ecran:b")), Some(screen));
        // Ensuite, DTLS et SRTP suivent l'adresse.
        assert_eq!(demux.route(addr(1), b"srtp"), Some(voice));
        assert_eq!(demux.route(addr(2), b"srtp"), Some(screen));
        assert_eq!(demux.route(addr(3), &stun("inconnu:c")), None);
    }

    #[test]
    fn forgotten_session_is_no_longer_routed() {
        let mut demux = Demux::default();
        let voice = key(1, MediaSession::Voice);
        demux.apply(RouteChange::Register("ancien".into(), voice));
        assert_eq!(demux.route(addr(1), &stun("ancien:a")), Some(voice));
        demux.apply(RouteChange::Forget(voice));
        assert_eq!(demux.route(addr(1), b"srtp"), None);
        assert_eq!(demux.route(addr(1), &stun("ancien:a")), None);
        // Session rouverte : nouveau `ufrag`, l'ancien ne route plus.
        demux.apply(RouteChange::Register("nouveau".into(), voice));
        demux.apply(RouteChange::Register("renouvele".into(), voice));
        assert_eq!(demux.route(addr(1), &stun("nouveau:a")), None);
        assert_eq!(demux.route(addr(1), &stun("renouvele:a")), Some(voice));
    }
}
