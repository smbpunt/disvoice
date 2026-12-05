//! Choix de l'adresse à annoncer parmi celles que le DNS renvoie.

use std::net::{IpAddr, SocketAddr};

/// Adresse à annoncer parmi `found`, pour un port UDP écoutant sur `bind`.
///
/// Sont écartées l'adresse « toutes les interfaces » et celles d'une
/// famille que le socket ne peut pas servir (IPv6 pour une écoute IPv4, et
/// l'inverse ; `::` sert les deux). Parmi le reste, la première IPv4 est
/// préférée : c'est elle que les box redirigent le plus souvent.
pub(super) fn choose(found: &[SocketAddr], bind: IpAddr) -> Option<SocketAddr> {
    let usable =
        |address: &&SocketAddr| !address.ip().is_unspecified() && servable_by(bind, address.ip());
    found
        .iter()
        .filter(usable)
        .find(|address| address.is_ipv4())
        .or_else(|| found.iter().find(usable))
        .copied()
}

/// Un socket écoutant sur `bind` peut-il recevoir pour `ip` ?
fn servable_by(bind: IpAddr, ip: IpAddr) -> bool {
    match bind {
        IpAddr::V4(_) => ip.is_ipv4(),
        IpAddr::V6(v6) if v6.is_unspecified() => true,
        IpAddr::V6(_) => ip.is_ipv6(),
    }
}

/// Adresse joignable seulement en local ou sur le réseau privé (boucle,
/// RFC 1918, lien local, ULA) : souvent le signe d'un DNS « split horizon »
/// ou d'une erreur de configuration, d'où un avertissement.
pub(super) fn is_local_only(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addresses(list: &[&str]) -> Vec<SocketAddr> {
        list.iter().map(|text| text.parse().unwrap()).collect()
    }

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn ipv4_is_preferred_on_a_dual_stack_socket() {
        let found = addresses(&["[2001:db8::1]:7444", "203.0.113.7:7444"]);
        assert_eq!(choose(&found, ip("::")), Some(found[1]));
        let only_v6 = addresses(&["[2001:db8::1]:7444"]);
        assert_eq!(choose(&only_v6, ip("::")), Some(only_v6[0]));
    }

    #[test]
    fn family_follows_the_listening_socket() {
        let found = addresses(&["[2001:db8::1]:7444", "203.0.113.7:7444"]);
        assert_eq!(choose(&found, ip("0.0.0.0")), Some(found[1]));
        assert_eq!(choose(&found, ip("2001:db8::2")), Some(found[0]));
        let only_v6 = addresses(&["[2001:db8::1]:7444"]);
        assert_eq!(choose(&only_v6, ip("0.0.0.0")), None);
    }

    #[test]
    fn unspecified_and_empty_results_are_refused() {
        let found = addresses(&["0.0.0.0:7444", "[::]:7444"]);
        assert_eq!(choose(&found, ip("::")), None);
        assert_eq!(choose(&[], ip("::")), None);
    }

    #[test]
    fn local_only_addresses_are_detected() {
        for local in [
            "127.0.0.1",
            "192.168.1.10",
            "10.0.0.2",
            "169.254.1.1",
            "::1",
            "fd00::1",
            "fe80::1",
        ] {
            assert!(is_local_only(ip(local)), "{local}");
        }
        for public in ["203.0.113.7", "2001:db8::1"] {
            assert!(!is_local_only(ip(public)), "{public}");
        }
    }
}
