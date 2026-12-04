//! Lien d'invitation (F104 à F107) : `disvoice://hôte:port?fp=<empreinte>`.
//! Fabrication et analyse, sans réseau ni système : le lien vient d'un clic
//! (texte transmis tel quel par le système) ou d'un collage, il n'est donc
//! jamais cru sur parole. Il ne porte ni mot de passe ni pseudo.

use std::fmt;
use std::str::FromStr;

use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;

/// Longueur maximale d'un lien, en octets : au-delà, il est refusé sans
/// être analysé.
pub const MAX_INVITE_LEN: usize = 512;

/// Schéma des liens, sans le « : ».
const SCHEME: &str = "disvoice";

/// Longueur maximale d'un nom d'hôte (DNS).
const MAX_HOST_LEN: usize = 253;

/// Caractères au plus d'une adresse affichée pour confirmation.
const MAX_SHOWN: usize = 60;

/// Lien d'invitation valide : l'adresse d'un serveur et l'empreinte de son
/// certificat, à épingler dès la première connexion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    address: ServerAddress,
    fingerprint: Fingerprint,
}

/// Lien refusé, avec la raison affichée à l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InviteError {
    /// Plus de [`MAX_INVITE_LEN`] octets.
    #[error("lien trop long")]
    TooLong,
    /// Autre schéma que `disvoice://`.
    #[error("ce n'est pas un lien disvoice://")]
    ForeignScheme,
    /// Hôte absent ou avec des caractères interdits, identifiants
    /// (`nom@hôte`), chemin ou fragment.
    #[error("adresse du serveur invalide")]
    InvalidHost,
    /// Port absent, nul ou hors bornes.
    #[error("port invalide")]
    InvalidPort,
    /// Pas d'empreinte (`fp=`) : lien tronqué ?
    #[error("empreinte du certificat absente, le lien est peut-être tronqué")]
    MissingFingerprint,
    /// Empreinte qui n'a pas 64 caractères hexadécimaux.
    #[error("empreinte du certificat invalide, le lien est peut-être tronqué")]
    InvalidFingerprint,
    /// Paramètre inconnu ou répété.
    #[error("paramètre inattendu dans le lien")]
    UnexpectedParameter,
}

impl Invite {
    /// Lien vers ce serveur, avec l'empreinte de son certificat (F104).
    pub fn new(address: ServerAddress, fingerprint: Fingerprint) -> Self {
        Self {
            address,
            fingerprint,
        }
    }

    /// Adresse du serveur.
    pub fn address(&self) -> &ServerAddress {
        &self.address
    }

    /// Empreinte du certificat à épingler.
    pub fn fingerprint(&self) -> Fingerprint {
        self.fingerprint
    }

    /// Le texte ressemble-t-il à un lien (même invalide) ? Sert à expliquer
    /// le refus d'un lien collé au lieu d'un « hôte invalide ».
    pub fn looks_like_link(text: &str) -> bool {
        let text = text.trim_start();
        text.get(..SCHEME.len() + 1)
            .is_some_and(|start| start.eq_ignore_ascii_case("disvoice:"))
    }
}

impl fmt::Display for Invite {
    /// `disvoice://hôte:port?fp=<64 hex>`, port toujours écrit.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{SCHEME}://{}?fp={}", self.address, self.fingerprint)
    }
}

impl FromStr for Invite {
    type Err = InviteError;

    /// Analyse un lien cliqué ou collé. Les blancs autour sont ignorés, le
    /// schéma est insensible à la casse et une barre oblique avant `?` est
    /// tolérée (certaines messageries l'ajoutent).
    fn from_str(text: &str) -> Result<Self, InviteError> {
        if text.len() > MAX_INVITE_LEN {
            return Err(InviteError::TooLong);
        }
        let text = text.trim();
        let rest = strip_scheme(text).ok_or(InviteError::ForeignScheme)?;
        let (authority, query) = match rest.split_once('?') {
            Some((authority, query)) => (authority, Some(query)),
            None => (rest, None),
        };
        let authority = authority.strip_suffix('/').unwrap_or(authority);
        let address = parse_authority(authority)?;
        let fingerprint = parse_query(query.ok_or(InviteError::MissingFingerprint)?)?;
        Ok(Self::new(address, fingerprint))
    }
}

/// Adresse à afficher pour confirmation : une adresse trop longue est
/// raccourcie par le début (« … »), pour que la fin du nom, le domaine
/// réel, reste visible (`jeux.example.org.attaquant.net` ne doit pas se
/// lire `jeux.example.org…`).
pub(crate) fn shown_address(address: &ServerAddress) -> String {
    let text = address.to_string();
    let count = text.chars().count();
    if count <= MAX_SHOWN {
        return text;
    }
    let tail: String = text.chars().skip(count - (MAX_SHOWN - 1)).collect();
    format!("…{tail}")
}

/// Reste du lien après `disvoice://`, schéma insensible à la casse.
fn strip_scheme(text: &str) -> Option<&str> {
    let (scheme, rest) = text.split_once("://")?;
    scheme.eq_ignore_ascii_case(SCHEME).then_some(rest)
}

/// `hôte:port` ou `[ipv6]:port` ; le port est obligatoire, et ni
/// identifiants, ni chemin, ni fragment, ni encodage `%` ne passent.
fn parse_authority(authority: &str) -> Result<ServerAddress, InviteError> {
    let (host, port_text) = match authority.strip_prefix('[') {
        Some(rest) => {
            let (host, port) = rest.split_once("]:").ok_or(InviteError::InvalidPort)?;
            if host.is_empty() || !host.chars().all(|c| c.is_ascii_hexdigit() || c == ':') {
                return Err(InviteError::InvalidHost);
            }
            (host, port)
        }
        None => {
            let (host, port) = authority.rsplit_once(':').ok_or(InviteError::InvalidPort)?;
            if !is_host_name(host) {
                return Err(InviteError::InvalidHost);
            }
            (host, port)
        }
    };
    let port = match port_text.parse::<u16>() {
        // Relu à l'écriture : refuse `+80` ou `080`.
        Ok(port) if port > 0 && port.to_string() == port_text => port,
        _ => return Err(InviteError::InvalidPort),
    };
    ServerAddress::new(host, port).map_err(|_| InviteError::InvalidHost)
}

/// Nom d'hôte ou IPv4 : lettres, chiffres, `-` et `.`, 253 caractères au
/// plus.
fn is_host_name(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= MAX_HOST_LEN
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

/// `fp=<64 hex>`, seul paramètre admis.
fn parse_query(query: &str) -> Result<Fingerprint, InviteError> {
    let mut fingerprint = None;
    for pair in query.split('&') {
        match pair.split_once('=') {
            Some(("fp", value)) if fingerprint.is_none() => {
                fingerprint = Some(parse_fingerprint(value)?);
            }
            _ => return Err(InviteError::UnexpectedParameter),
        }
    }
    fingerprint.ok_or(InviteError::MissingFingerprint)
}

fn parse_fingerprint(value: &str) -> Result<Fingerprint, InviteError> {
    if value.len() != 64 || !value.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(InviteError::InvalidFingerprint);
    }
    value.parse().map_err(|_| InviteError::InvalidFingerprint)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fingerprint() -> Fingerprint {
        Fingerprint::of_certificate(b"certificat")
    }

    fn link(rest: &str) -> String {
        format!("disvoice://{rest}")
    }

    /// F104 : le lien fabriqué a la forme attendue et se relit à l'identique.
    #[test]
    fn a_made_link_reads_back() {
        let address = ServerAddress::new("Jeux.Example.org", 7443).unwrap();
        let invite = Invite::new(address.clone(), fingerprint());
        let text = invite.to_string();
        assert_eq!(
            text,
            format!("disvoice://jeux.example.org:7443?fp={}", fingerprint())
        );
        assert_eq!(text.parse::<Invite>(), Ok(invite));
        let ipv6 = Invite::new(ServerAddress::new("::1", 9000).unwrap(), fingerprint());
        assert_eq!(ipv6.to_string().parse::<Invite>(), Ok(ipv6.clone()));
        assert!(ipv6.to_string().starts_with("disvoice://[::1]:9000?fp="));
    }

    /// F105, F106 : un lien valide donne l'hôte, le port et l'empreinte,
    /// quelle que soit la casse ; blancs et barre finale tolérés.
    #[test]
    fn a_valid_link_gives_address_and_fingerprint() {
        let upper = fingerprint().to_string().to_uppercase();
        let invite: Invite = format!("  DisVoice://Jeux.example.org:9000/?fp={upper}\n")
            .parse()
            .unwrap();
        assert_eq!(invite.address().to_string(), "jeux.example.org:9000");
        assert_eq!(invite.fingerprint(), fingerprint());
    }

    /// F105 : un lien tronqué est refusé, à chaque endroit de la coupure.
    #[test]
    fn a_truncated_link_is_refused() {
        let full = Invite::new(
            ServerAddress::new("h.example", 7443).unwrap(),
            fingerprint(),
        )
        .to_string();
        for end in 0..full.len() {
            assert!(full[..end].parse::<Invite>().is_err(), "{}", &full[..end]);
        }
        assert_eq!(
            link("h.example:7443").parse::<Invite>(),
            Err(InviteError::MissingFingerprint)
        );
        let short = &fingerprint().to_string()[..63];
        assert_eq!(
            link(&format!("h.example:7443?fp={short}")).parse::<Invite>(),
            Err(InviteError::InvalidFingerprint)
        );
    }

    /// F105 : au-delà de 512 octets, le lien est refusé avant analyse.
    #[test]
    fn a_too_long_link_is_refused() {
        let host = "a".repeat(MAX_INVITE_LEN);
        assert_eq!(
            link(&format!("{host}:1?fp={}", fingerprint())).parse::<Invite>(),
            Err(InviteError::TooLong)
        );
    }

    /// F105 : empreinte fausse (longueur, caractères), refusée.
    #[test]
    fn a_wrong_fingerprint_is_refused() {
        let good = fingerprint().to_string();
        for bad in [
            format!("{good}00"),
            format!("z{}", &good[1..]),
            String::new(),
            format!("+{}", &good[1..]),
        ] {
            assert_eq!(
                link(&format!("h:1?fp={bad}")).parse::<Invite>(),
                Err(InviteError::InvalidFingerprint),
                "{bad}"
            );
        }
    }

    /// F105 : un autre schéma, ou pas de schéma du tout, est refusé.
    #[test]
    fn a_foreign_scheme_is_refused() {
        let query = format!("fp={}", fingerprint());
        for text in [
            format!("https://h.example:7443?{query}"),
            format!("disvoicex://h:1?{query}"),
            format!("disvoice:h:1?{query}"),
            format!("h.example:7443?{query}"),
            String::new(),
        ] {
            assert_eq!(
                text.parse::<Invite>(),
                Err(InviteError::ForeignScheme),
                "{text}"
            );
        }
    }

    /// F104 : ni identifiants, ni chemin, ni paramètre en plus ; le port
    /// est obligatoire.
    #[test]
    fn anything_else_in_the_link_is_refused() {
        let fp = fingerprint();
        let cases = [
            (
                format!("alice:secret@h:1?fp={fp}"),
                InviteError::InvalidHost,
            ),
            (format!("h/chemin:1?fp={fp}"), InviteError::InvalidHost),
            (format!("h%2e:1?fp={fp}"), InviteError::InvalidHost),
            (format!(":1?fp={fp}"), InviteError::InvalidHost),
            (format!("[zz]:1?fp={fp}"), InviteError::InvalidHost),
            (format!("h?fp={fp}"), InviteError::InvalidPort),
            (format!("h:0?fp={fp}"), InviteError::InvalidPort),
            (format!("h:070?fp={fp}"), InviteError::InvalidPort),
            (format!("h:70000?fp={fp}"), InviteError::InvalidPort),
            (
                format!("h:1?fp={fp}&pseudo=bob"),
                InviteError::UnexpectedParameter,
            ),
            (
                format!("h:1?fp={fp}&fp={fp}"),
                InviteError::UnexpectedParameter,
            ),
            (format!("h:1?fp={fp}#x"), InviteError::InvalidFingerprint),
        ];
        for (rest, expected) in cases {
            assert_eq!(link(&rest).parse::<Invite>(), Err(expected), "{rest}");
        }
    }

    /// Un hôte non ASCII (homographe : « е » cyrillique), un blanc dans
    /// l'hôte ou une zone IPv6 sont refusés.
    #[test]
    fn lookalike_hosts_are_refused() {
        let fp = fingerprint();
        for rest in [
            format!("j\u{435}ux.example.org:1?fp={fp}"),
            format!("jeux.exampl\u{e9}.org:1?fp={fp}"),
            format!("je ux.example.org:1?fp={fp}"),
            format!("jeux.example.org :1?fp={fp}"),
            format!("[fe80::1%eth0]:1?fp={fp}"),
            format!("[fe80::1%25eth0]:1?fp={fp}"),
        ] {
            assert_eq!(
                link(&rest).parse::<Invite>(),
                Err(InviteError::InvalidHost),
                "{rest}"
            );
        }
    }

    /// Une adresse longue s'affiche raccourcie par le début : le domaine
    /// réel reste lisible ; une adresse courte est inchangée.
    #[test]
    fn a_long_address_is_shown_by_its_end() {
        let short: ServerAddress = "jeux.example.org:9000".parse().unwrap();
        assert_eq!(shown_address(&short), "jeux.example.org:9000");
        let host = format!(
            "jeux.example.org.{}attaquant.net",
            "sous-domaine.".repeat(15)
        );
        let long = ServerAddress::new(&host, 9000).unwrap();
        let shown = shown_address(&long);
        assert_eq!(shown.chars().count(), MAX_SHOWN);
        assert!(shown.starts_with('…'));
        assert!(shown.ends_with(".attaquant.net:9000"), "{shown}");
    }

    #[test]
    fn links_are_recognised_before_parsing() {
        assert!(Invite::looks_like_link(" DISVOICE://tronqué"));
        assert!(!Invite::looks_like_link("jeux.example.org"));
        assert!(!Invite::looks_like_link("disv"));
    }
}
