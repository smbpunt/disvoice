//! Démultiplexage des datagrammes UDP entre les sessions WebRTC, par
//! (utilisateur, session) : logique pure. Un paquet STUN porte, dans son
//! attribut USERNAME, le `ufrag` ICE du serveur (« serveur:client »), qui
//! désigne la session ; il lui est remis tel quel. L'adresse source n'est
//! retenue (pour DTLS, SRTP et SRTCP) qu'une fois que la session a vérifié
//! l'intégrité du STUN (MESSAGE-INTEGRITY, mot de passe ICE) et l'a dit
//! (`RouteChange::Learn`) : un `ufrag` seul, qui circule en clair, ne
//! détourne rien.
//!
//! Une adresse déjà retenue pour une session n'est jamais donnée à une
//! autre tant que la première est ouverte, et chaque session retient au
//! plus `MAX_ADDRESSES_PER_SESSION` adresses (la moins récemment vérifiée
//! est oubliée) : la table reste bornée par le nombre de sessions.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::time::Instant;

use disvoice_protocol::{MediaSession, UserId};

/// Adresses retenues au plus par session : autant que de candidats ICE
/// acceptés d'un client (`link`), pour que l'adresse en usage ne soit
/// jamais chassée par les vérifications des autres.
const MAX_ADDRESSES_PER_SESSION: usize = 16;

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
    /// La session a reçu de cette adresse un STUN dont elle a vérifié
    /// l'intégrité : ce qui en vient lui revient.
    Learn(SocketAddr, RouteKey),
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
    /// Adresses retenues de chaque session, de la plus ancienne à la plus
    /// récente.
    addresses: HashMap<RouteKey, VecDeque<SocketAddr>>,
}

impl Demux {
    /// Applique un changement de la table.
    pub(crate) fn apply(&mut self, change: RouteChange) {
        match change {
            RouteChange::Register(ufrag, key) => {
                self.ufrags.retain(|_, known| *known != key);
                self.ufrags.insert(ufrag, key);
            }
            RouteChange::Learn(source, key) => self.learn(source, key),
            RouteChange::Forget(key) => {
                self.ufrags.retain(|_, known| *known != key);
                if let Some(addresses) = self.addresses.remove(&key) {
                    for address in addresses {
                        self.known.remove(&address);
                    }
                }
            }
        }
    }

    /// Retient `source` pour `key`, sauf si une autre session la tient ;
    /// une adresse déjà retenue redevient la plus récente.
    fn learn(&mut self, source: SocketAddr, key: RouteKey) {
        match self.known.get(&source) {
            Some(owner) if *owner != key => return,
            Some(_) => {
                if let Some(addresses) = self.addresses.get_mut(&key) {
                    addresses.retain(|address| *address != source);
                }
            }
            None => {}
        }
        let addresses = self.addresses.entry(key).or_default();
        addresses.push_back(source);
        self.known.insert(source, key);
        if addresses.len() > MAX_ADDRESSES_PER_SESSION
            && let Some(oldest) = addresses.pop_front()
        {
            self.known.remove(&oldest);
        }
    }

    /// Session destinataire d'un datagramme venu de `source` : par le
    /// `ufrag` d'un paquet STUN, sinon par l'adresse déjà retenue.
    pub(crate) fn route(&self, source: SocketAddr, data: &[u8]) -> Option<RouteKey> {
        stun_server_ufrag(data)
            .and_then(|ufrag| self.ufrags.get(ufrag).copied())
            .or_else(|| self.known.get(&source).copied())
    }
}

/// Le datagramme est-il un message STUN avec un USERNAME (une vérification
/// ICE) ?
pub(crate) fn is_ice_check(data: &[u8]) -> bool {
    stun_server_ufrag(data).is_some()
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
    fn stun_routes_by_session_and_verified_addresses_are_remembered() {
        let mut demux = Demux::default();
        let voice = key(1, MediaSession::Voice);
        let screen = key(1, MediaSession::Screen);
        demux.apply(RouteChange::Register("voix".into(), voice));
        demux.apply(RouteChange::Register("ecran".into(), screen));
        assert_eq!(demux.route(addr(1), b"dtls avant stun"), None);
        assert_eq!(demux.route(addr(1), &stun("voix:a")), Some(voice));
        assert_eq!(demux.route(addr(2), &stun("ecran:b")), Some(screen));
        // Le `ufrag` seul ne fait rien retenir.
        assert_eq!(demux.route(addr(1), b"srtp"), None);
        // Intégrité vérifiée par la session : DTLS et SRTP suivent l'adresse.
        demux.apply(RouteChange::Learn(addr(1), voice));
        demux.apply(RouteChange::Learn(addr(2), screen));
        assert_eq!(demux.route(addr(1), b"srtp"), Some(voice));
        assert_eq!(demux.route(addr(2), b"srtp"), Some(screen));
        assert_eq!(demux.route(addr(3), &stun("inconnu:c")), None);
    }

    /// Un membre qui envoie du STUN avec son propre `ufrag` depuis une
    /// adresse usurpée ne détourne pas les datagrammes de la victime.
    #[test]
    fn an_address_is_never_taken_from_another_session() {
        let mut demux = Demux::default();
        let victim = key(1, MediaSession::Voice);
        let thief = key(2, MediaSession::Screen);
        demux.apply(RouteChange::Register("victime".into(), victim));
        demux.apply(RouteChange::Register("voleur".into(), thief));
        demux.apply(RouteChange::Learn(addr(1), victim));
        // Le STUN usurpé atteint la session du voleur, qui le vérifie…
        assert_eq!(demux.route(addr(1), &stun("voleur:x")), Some(thief));
        // … mais l'adresse reste à la victime.
        demux.apply(RouteChange::Learn(addr(1), thief));
        assert_eq!(demux.route(addr(1), b"srtp"), Some(victim));
        // Libérée par la fermeture de la session, elle peut être reprise.
        demux.apply(RouteChange::Forget(victim));
        demux.apply(RouteChange::Learn(addr(1), thief));
        assert_eq!(demux.route(addr(1), b"srtp"), Some(thief));
    }

    /// Des milliers d'adresses d'une même session ne font pas grossir la
    /// table : seules les plus récentes restent.
    #[test]
    fn addresses_per_session_are_bounded() {
        let mut demux = Demux::default();
        let screen = key(1, MediaSession::Screen);
        for port in 1..=5000 {
            demux.apply(RouteChange::Learn(addr(port), screen));
        }
        assert_eq!(demux.known.len(), MAX_ADDRESSES_PER_SESSION);
        assert_eq!(demux.route(addr(5000), b"srtp"), Some(screen));
        assert_eq!(demux.route(addr(1), b"srtp"), None);
        // Une adresse déjà retenue ne compte pas deux fois, et redevient la
        // plus récente : l'adresse en usage n'est pas chassée.
        let oldest = 5001 - u16::try_from(MAX_ADDRESSES_PER_SESSION).unwrap();
        demux.apply(RouteChange::Learn(addr(oldest), screen));
        demux.apply(RouteChange::Learn(addr(9000), screen));
        assert_eq!(demux.addresses[&screen].len(), MAX_ADDRESSES_PER_SESSION);
        assert_eq!(demux.route(addr(oldest), b"srtp"), Some(screen));
        assert_eq!(demux.route(addr(oldest + 1), b"srtp"), None);
        demux.apply(RouteChange::Forget(screen));
        assert!(demux.known.is_empty() && demux.addresses.is_empty());
    }

    #[test]
    fn forgotten_session_is_no_longer_routed() {
        let mut demux = Demux::default();
        let voice = key(1, MediaSession::Voice);
        demux.apply(RouteChange::Register("ancien".into(), voice));
        assert_eq!(demux.route(addr(1), &stun("ancien:a")), Some(voice));
        demux.apply(RouteChange::Learn(addr(1), voice));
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
